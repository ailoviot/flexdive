"""Hace de GitHub para los oídos: redirige, reanuda y limita la velocidad. servir(puerto, MB/s) -> lista de pedidos."""
import http.server, os, struct, tempfile, zlib, socketserver, threading, time
V=r'D:\ControDesk\programa\datos\voz'
N={'parakeet-README.md':r'parakeet\README.md','parakeet-tokens.txt':r'parakeet\tokens.txt','parakeet-joiner.int8.onnx':r'parakeet\joiner.int8.onnx','parakeet-decoder.int8.onnx':r'parakeet\decoder.int8.onnx','parakeet-encoder.int8.onnx.gz':r'parakeet\encoder.int8.onnx','whisper-small-q5_1.bin':'ggml-small-q5_1.bin'}
# Los ligeros se sirven tal como se van a publicar.
LIGEROS=os.environ.get('LIGEROS', r'D:\ControDesk\descargas\oidos-ligeros'); L={f'tinyasr-{m}.tzf.gz' for m in ('ar','hi-mr-ur','ja','ko')}
MIDE=449608573  # lo que dice nucleo::oidos
def comprimido(modelo, mide):
    """El modelo en gzip con el tamaño exacto del publicado: cada zlib comprime distinto, y lo que falta se rellena con bloques vacíos."""
    z=os.path.join(tempfile.gettempdir(),'oido-publicado.gz')
    if os.path.exists(z) and os.path.getsize(z)==mide: return z
    c=zlib.compressobj(9,8,-15,9,zlib.Z_HUFFMAN_ONLY); trozos=[]; crc=n=0
    with open(modelo,'rb') as f:
        while (b:=f.read(1<<22)): crc=zlib.crc32(b,crc); n+=len(b); trozos.append(c.compress(b))
    trozos.append(c.flush()); falta=mide-18-sum(map(len,trozos)); assert falta>=0, falta
    nombre=falta%5; cabeza=b'\x1f\x8b\x08'+bytes([8 if nombre else 0])+b'\0'*4+b'\0\xff'+(b'x'*(nombre-1)+b'\0' if nombre else b'')
    with open(z,'wb') as f:
        f.write(cabeza+b'\0\0\0\xff\xff'*(falta//5)); f.writelines(trozos); f.write(struct.pack('<II',crc,n))
    assert os.path.getsize(z)==mide; return z
def servir(puerto, mbs, voz=V, sep='\\'):
    vistos=[]; grande=comprimido(os.path.join(voz,'parakeet','encoder.int8.onnx'),MIDE)
    class S(http.server.BaseHTTPRequestHandler):
        protocol_version='HTTP/1.1'
        def log_message(s,*a): pass
        def do_GET(s):
            n=s.path.split('?')[0].split('/')[-1]; r=s.headers.get('Range')
            if s.server.server_port==puerto:
                s.send_response(302); s.send_header('Location',f'http://localhost:{puerto+1}{s.path}?firma=x'); s.send_header('Content-Length','0'); s.end_headers(); return
            vistos.append((n,r))
            if n not in N and n not in L: s.send_response(404); s.send_header('Content-Length','0'); s.end_headers(); return
            f=open(os.path.join(LIGEROS,n) if n in L else grande if n.endswith('.gz') else os.path.join(voz,N[n].replace('\\',sep)),'rb'); t=os.fstat(f.fileno()).st_size; d=int(r[6:].rstrip('-')) if r else 0; f.seek(d)
            s.send_response(206 if r else 200); s.send_header('Content-Length',str(t-d)); s.end_headers()
            try:
                while (b:=f.read(1<<20)): s.wfile.write(b); time.sleep(1/mbs)
            except OSError: pass
    class H(http.server.ThreadingHTTPServer):
        # La de fábrica pregunta el nombre del equipo: en un Mac tarda medio minuto.
        def server_bind(s): socketserver.TCPServer.server_bind(s); s.server_name,s.server_port=s.server_address[:2]
    for q in (puerto,puerto+1):
        h=H(('127.0.0.1',q),S); h.daemon_threads=True; threading.Thread(target=h.serve_forever,daemon=True).start()
    return vistos
if __name__=='__main__':
    import sys; servir(int(sys.argv[1]),float(sys.argv[2]),sys.argv[3],'/'); time.sleep(3600)
