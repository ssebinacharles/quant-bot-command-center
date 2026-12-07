#!/usr/bin/env python3
"""Exercise built local API/nginx images with disposable synthetic state only.

Build images first. Does not publish images, attach broker accounts, or use user ledgers.
"""
import argparse
import json
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--docker-host', default='unix:///var/run/docker.sock')
    parser.add_argument('--api-image', default='snail-ai-m1-api:local')
    parser.add_argument('--frontend-image', default='snail-ai-m1-frontend:local')
    args = parser.parse_args()
    env = {k: v for k, v in os.environ.items() if k not in {
        'DOCKER_HOST', 'DOCKER_CONTEXT', 'DOCKER_TLS', 'DOCKER_TLS_VERIFY', 'DOCKER_CERT_PATH'}}
    base = ['docker', '--host=' + args.docker_host]
    def docker(*command):
        return subprocess.check_output(base + list(command), env=env, text=True, stderr=subprocess.STDOUT).strip()
    name = 'snail-m1-fixture-' + secrets.token_hex(5)
    containers = []
    network = None
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def check(condition, label):
        assert condition, label
        print('PASS: ' + label, flush=True)
    with tempfile.TemporaryDirectory(prefix='snail-docker-fixture-') as temp:
        password = secrets.token_hex(24)
        suffix = '.exe' if os.name == 'nt' else ''
        hashed = subprocess.run([str(ROOT/'rust-backend/target/debug'/('snail-hash-password'+suffix)), '--stdin'],
                                input=password, text=True, capture_output=True, check=True).stdout.strip()
        fixture = Path(temp)/'fixture.env'
        fixture.write_text('SNAIL_ADMIN_USER=docker-fixture\nSNAIL_ADMIN_PASSWORD_HASH='+hashed+
                           '\nSNAIL_BRIDGE_TOKEN='+secrets.token_hex(32)+'\nRUST_LOG=warn\n')
        fixture.chmod(0o600)
        try:
            network = docker('network', 'create', name)
            api = docker('run', '-d', '--network', name, '--network-alias', 'api', '--env-file', str(fixture), args.api_image)
            containers.append(api)
            frontend = docker('run', '-d', '--network', name, '-p', '127.0.0.1::8080', args.frontend_image)
            containers.append(frontend)
            address = docker('port', frontend, '8080/tcp')
            origin = 'http://' + address
            token = None
            def call(path, body=None, raw=False):
                request = urllib.request.Request(origin+path, headers={'Content-Type':'application/json',
                    **({'Authorization':'Bearer '+token} if token else {})},
                    data=None if body is None else json.dumps(body).encode())
                with opener.open(request, timeout=5) as response:
                    data = response.read()
                    return data.decode() if raw else json.loads(data)
            for _ in range(120):
                try:
                    live = call('/health/live')
                    break
                except (OSError, urllib.error.URLError):
                    if docker('inspect', '--format', '{{.State.Running}}', frontend) != 'true':
                        raise RuntimeError('Frontend exited: '+docker('logs', frontend)[-2000:])
                    time.sleep(.1)
            else:
                raise TimeoutError('Container pair did not become healthy')
            check(live is not None and '<div id="root"></div>' in call('/', raw=True), 'non-root nginx serves built React and proxies actual API health')
            docker('exec', frontend, 'sh', '-c', 'test -r /usr/share/nginx/html/favicon.svg')
            check(True, 'restrictive source permissions do not hide copied public assets')
            token = call('/api/auth/login/', {'username':'docker-fixture','password':password})['token']
            system = call('/api/alpha/system/')
            version = json.loads((ROOT/'frontend/package.json').read_text())['version']
            check(system['version'] == version and not system['live_available'], 'release API authenticates through nginx and keeps funded execution unavailable')
            config = {'source_id':'SYNTHETIC-DOCKER-TEST','history_bars':240,'markets':[
                {'symbol':'EURUSD','broker_symbol':'EURUSD','point_size':.00001,
                 'timeframes':[{'timeframe':tf,'offset_seconds':0} for tf in ['M1','M5','M15','H1','H4','D1']],
                 'windows':[{'start_minute':0,'end_minute':10080}],'closures':[]}]}
            call('/api/alpha/intelligence/config/', {'expected_config_id':None,'config':config})
            captured = call('/api/alpha/intelligence/aligned/', {'symbol':'EURUSD'})
            replay = call('/api/alpha/intelligence/aligned/'+captured['id']+'/replay')
            check(captured['snapshot']['readiness']=='BLOCKED' and replay['passed'], 'container applies additive migration and persists/replays fail-closed aligned evidence')
            native_file = ROOT/'validation/m1-native-engine.json'
            if native_file.exists():
                native = json.loads(native_file.read_text())
                check(native['engine_hash']==system['engine_hash'], 'native and container engine fingerprints include identical source and worker inputs')
            result = {'version':system['version'],'engine_hash':system['engine_hash'],
                      'api_image':docker('image','inspect','--format','{{.Id}}',args.api_image),
                      'frontend_image':docker('image','inspect','--format','{{.Id}}',args.frontend_image),
                      'fixture':'SYNTHETIC ONLY','passed':True}
            (ROOT/'validation/m1-docker-results.json').write_text(json.dumps(result,indent=2)+'\n')
            print('DOCKER_SMOKE_PASSED — disposable fixture containers removed; no broker connection', flush=True)
        finally:
            for cid in reversed(containers):
                subprocess.run(base+['rm','-f',cid],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,check=False)
            if network:
                subprocess.run(base+['network','rm',network],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,check=False)

if __name__ == '__main__':
    main()
