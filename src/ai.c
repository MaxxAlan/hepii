#define UNICODE
#define _UNICODE
#include "ai.h"
#include "util.h"
#include "net.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static char g_provider[32] = "pollinations";
static char g_key[256] = "";
static char g_model[64] = "openai";
static char g_custom[512] = "";

void ai_init(const wchar_t *dir) {
    wchar_t ini[MAX_PATH];
    _snwprintf(ini, MAX_PATH - 1, L"%s\\app.ini", dir);
    ini[MAX_PATH - 1] = 0;
    ini_get(ini, "ai", "provider", "pollinations", g_provider, sizeof(g_provider));
    ini_get(ini, "ai", "gemini_key", "", g_key, sizeof(g_key));
    ini_get(ini, "ai", "model", "openai", g_model, sizeof(g_model));
    ini_get(ini, "ai", "custom_url", "", g_custom, sizeof(g_custom));
}

int ai_has_vision(void) { return g_key[0] != 0; }

static void seterr(char **err, const char *m) { if (err) *err = _strdup(m); }

/* ---- tiny JSON helpers ---------------------------------------------- */
static char *json_escape(const char *s) {
    size_t n = strlen(s);
    char *o = (char *)malloc(n * 6 + 8);
    if (!o) return NULL;
    char *p = o;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        switch (c) {
            case '"':  *p++ = '\\'; *p++ = '"';  break;
            case '\\': *p++ = '\\'; *p++ = '\\'; break;
            case '\n': *p++ = '\\'; *p++ = 'n';  break;
            case '\r': *p++ = '\\'; *p++ = 'r';  break;
            case '\t': *p++ = '\\'; *p++ = 't';  break;
            default:
                if (c < 0x20) { sprintf(p, "\\u%04x", c); p += 6; }
                else *p++ = (char)c;
        }
    }
    *p = 0;
    return o;
}

static char *json_pick_text(const char *body) {
    const char *k = strstr(body, "\"text\":");
    if (!k) return NULL;
    k += 7;
    while (*k == ' ' || *k == '\t' || *k == '\n' || *k == '\r') k++;
    if (*k != '"') return NULL;
    k++;
    size_t cap = strlen(k) + 1, j = 0;
    char *o = (char *)malloc(cap);
    if (!o) return NULL;
    while (*k && *k != '"') {
        if (*k == '\\' && k[1]) {
            k++;
            switch (*k) {
                case 'n': o[j++] = '\n'; break;
                case 't': o[j++] = '\t'; break;
                case 'r': o[j++] = '\r'; break;
                case 'u': {
                    if (k[1] && k[2] && k[3] && k[4]) {
                        char hex[5] = {k[1], k[2], k[3], k[4], 0};
                        unsigned cp = (unsigned)strtoul(hex, NULL, 16);
                        if (cp < 0x80) o[j++] = (char)cp;
                        else if (cp < 0x800) { o[j++] = (char)(0xC0 | (cp >> 6)); o[j++] = (char)(0x80 | (cp & 0x3F)); }
                        else { o[j++] = (char)(0xE0 | (cp >> 12)); o[j++] = (char)(0x80 | ((cp >> 6) & 0x3F)); o[j++] = (char)(0x80 | (cp & 0x3F)); }
                        k += 4;
                    }
                    break;
                }
                default: o[j++] = *k;
            }
            k++;
        } else {
            o[j++] = *k++;
        }
    }
    o[j] = 0;
    return o;
}

/* ---- prompt ---------------------------------------------------------- */
static const char *PROMPT_TXT =
    "Bạn là trợ lý giải đề thi. Trả lời CỰC NGẮN GỌN bằng tiếng Việt.\n"
    "Nếu là trắc nghiệm: ghi đáp án đúng (chữ cái + nội dung) ở dòng đầu, "
    "sau đó tối đa 2 dòng giải thích.\n"
    "Nếu là tự luận: đưa dàn ý + ý chính, gạch đầu dòng ngắn.\n"
    "Không chào hỏi, không nhắc lại đề.\n\nDE:\n";

static const char *PROMPT_IMG =
    "Anh chup de thi. Doc de trong anh va giai. Tra loi CUC NGAN GON bang tieng Viet: "
    "neu trac nghiem thi ghi dap an dung o dong dau roi 1-2 dong giai thich; "
    "neu tu luan thi dan y ngan. Khong chao hoi.";

/* ---- providers ------------------------------------------------------- */
char *ai_text(const char *question, char **err) {
    if (err) *err = NULL;
    if (!question || !*question) { seterr(err, "empty"); return NULL; }

    size_t cap = strlen(PROMPT_TXT) + strlen(question) + 8;
    char *prompt = (char *)malloc(cap);
    _snprintf(prompt, cap - 1, "%s%s", PROMPT_TXT, question);
    prompt[cap - 1] = 0;

    char *result = NULL;

    if (_stricmp(g_provider, "custom") == 0 && g_custom[0]) {
        char *enc = url_encode(prompt);
        wchar_t url[4096];
        _snwprintf(url, 4095, L"%hs%lsq=%hs", g_custom,
                   strchr(g_custom, '?') ? L"&" : L"?", enc);
        url[4095] = 0;
        char *resp = http_request(url, NULL, NULL, err);
        if (resp) result = resp;
        free(enc);
    } else if (_stricmp(g_provider, "gemini") == 0 && g_key[0]) {
        char *esc = json_escape(prompt);
        size_t bcap = strlen(esc) + 1024;
        char *body = (char *)malloc(bcap);
        _snprintf(body, bcap - 1,
                  "{\"contents\":[{\"parts\":[{\"text\":\"%s\"}]}],"
                  "\"generationConfig\":{\"maxOutputTokens\":1024,\"temperature\":0.2}}",
                  esc);
        body[bcap - 1] = 0;
        wchar_t url[1024];
        _snwprintf(url, 1023,
                   L"https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:generateContent?key=%hs",
                   g_key);
        url[1023] = 0;
        char *resp = http_request(url, body, NULL, err);
        if (resp) { result = json_pick_text(resp); free(resp); }
        free(body); free(esc);
    } else {
        char *enc = url_encode(prompt);
        wchar_t url[16384];
        _snwprintf(url, 16383, L"https://text.pollinations.ai/%hs?model=%hs&private=true", enc, g_model);
        url[16383] = 0;
        char *resp = http_request(url, NULL, NULL, err);
        if (resp) {
            if (resp[0] == '{') { result = json_pick_text(resp); free(resp); }
            else result = resp;
        }
        free(enc);
    }
    free(prompt);
    if (!result && err && !*err) seterr(err, "no answer");
    return result;
}

char *ai_image(const wchar_t *png_path, char **err) {
    if (err) *err = NULL;
    if (!ai_has_vision()) { seterr(err, "NO_VISION"); return NULL; }

    size_t n = 0;
    unsigned char *raw = (unsigned char *)read_file(png_path, &n);
    if (!raw) { seterr(err, "read png"); return NULL; }
    char *b64 = b64_encode(raw, n);
    free(raw);
    if (!b64) { seterr(err, "b64"); return NULL; }

    char *pesc = json_escape(PROMPT_IMG);
    size_t bcap = strlen(b64) + strlen(pesc) + 2048;
    char *body = (char *)malloc(bcap);
    _snprintf(body, bcap - 1,
              "{\"contents\":[{\"parts\":[{\"text\":\"%s\"},"
              "{\"inline_data\":{\"mime_type\":\"image/png\",\"data\":\"%s\"}}]}],"
              "\"generationConfig\":{\"maxOutputTokens\":1024,\"temperature\":0.1}}",
              pesc, b64);
    body[bcap - 1] = 0;

    wchar_t url[1024];
    _snwprintf(url, 1023,
               L"https://generativelanguage.googleapis.com/v1beta/models/gemini-2.0-flash:generateContent?key=%hs",
               g_key);
    url[1023] = 0;

    char *resp = http_request(url, body, NULL, err);
    char *result = resp ? json_pick_text(resp) : NULL;
    if (resp) free(resp);
    free(body); free(pesc); free(b64);
    if (!result && err && !*err) seterr(err, "no answer");
    return result;
}
