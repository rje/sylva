"""Gate 10: draws ten names from pool.txt by a commit's hash. Nobody chooses. Usage: draw.py <full commit hash>"""
import hashlib, os, sys
here = os.path.dirname(os.path.abspath(__file__))
names = [l.split('|')[0].strip() for l in open(os.path.join(here, 'pool.txt')) if l.strip()]
print('\n'.join(sorted(names, key=lambda n: hashlib.sha256(f'{sys.argv[1]} gate10 {n}'.encode()).hexdigest())[:10]))
