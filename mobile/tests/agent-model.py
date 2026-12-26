"""A loopback Responses endpoint for the opt-in real Codex integration test."""
import http.server
import json
from pathlib import Path
import sys


class Model(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert "data:image/png;base64,iVBOR" in json.dumps(request["input"])
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        text = "Local test response"
        item = dict(type="message", id="msg1", role="assistant",
                    content=[dict(type="output_text", text=text)])
        for event in [
            dict(type="response.created", response=dict(id="r1")),
            dict(type="response.output_item.added", item=dict(item, content=[])),
            dict(type="response.output_text.delta", delta=text),
            dict(type="response.output_item.done", item=item),
            dict(type="response.completed", response=dict(id="r1")),
        ]:
            self.wfile.write(("data: " + json.dumps(event) + "\n\n").encode())


server = http.server.HTTPServer(("127.0.0.1", 0), Model)
Path(sys.argv[1], "config.toml").write_text(f"""
model_provider = "localtest"
model = "gpt-5"
[model_providers.localtest]
name = "Local test"
base_url = "http://127.0.0.1:{server.server_port}/v1"
wire_api = "responses"
""")
server.serve_forever()
