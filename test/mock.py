import http.server, socketserver, urllib.parse, sys

class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        q = urllib.parse.urlparse(self.path)
        p = urllib.parse.parse_qs(q.query)
        body = ("ĐÁP ÁN: B) 391\n17 x 23 = 391 (tính nhẩm: 17*20=340, 17*3=51).\n"
                "nhận được đề: " + (p.get("q", [""])[0][:120])).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *a):
        pass

socketserver.TCPServer.allow_reuse_address = True
with socketserver.TCPServer(("127.0.0.1", 8099), H) as s:
    s.serve_forever()
