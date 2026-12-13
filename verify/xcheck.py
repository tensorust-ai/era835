"""Independent 835 balancing check (separate implementation, Decimal arithmetic) to cross-verify era835."""
import sys, re, json
from decimal import Decimal as D
def segs(raw):
    raw = raw.lstrip('\ufeff').lstrip()
    el, comp, term = '*', ':', '~'
    if raw.startswith('ISA'):
        el = raw[3]; parts = raw.split(el)
        comp = parts[16][0]; term = parts[16][1]
    if term not in '\r\n': raw = raw.replace('\r','').replace('\n','')
    else: raw = raw.replace('\r\n','\n').replace('\r','\n'); term='\n'
    return [s.strip().split(el) for s in raw.split(term) if s.strip()], comp
def n(x):
    try: return D(x)
    except Exception: return D(0)
def check(raw):
    ss, comp = segs(raw); txns=[]; t=None
    for s in ss:
        g = lambda i: s[i] if len(s)>i else ''
        if s[0]=='ST': t={'bpr':D(0),'clp':[],'plb':D(0)}; txns.append(t)
        if t is None: continue
        if s[0]=='BPR': t['bpr']= n(g(2)) * (-1 if g(3)=='D' else 1)
        elif s[0]=='CLP': t['clp'].append({'chg':n(g(3)),'paid':n(g(4)),'cas':D(0),'svc':[]})
        elif s[0]=='SVC' and t['clp']: t['clp'][-1]['svc'].append({'chg':n(g(2)),'paid':n(g(3)),'cas':D(0),'has':False})
        elif s[0]=='CAS' and t['clp']:
            tot = sum((n(s[i]) for i in range(3, min(len(s),19), 3)), D(0))
            c=t['clp'][-1]
            if c['svc']: c['svc'][-1]['cas']+=tot; c['svc'][-1]['has']=True
            else: c['cas']+=tot
        elif s[0]=='PLB':
            t['plb'] += sum((n(s[i]) for i in range(4, len(s), 2)), D(0))
    bad=0
    for t in txns:
        for c in t['clp']:
            for v in c['svc']:
                if (v['has'] or v['chg']==v['paid']) and v['chg']-v['cas']!=v['paid']: bad+=1
            if c['chg']-c['cas']-sum((v['cas'] for v in c['svc']),D(0))!=c['paid']: bad+=1
        if sum((c['paid'] for c in t['clp']),D(0))-t['plb']!=t['bpr']: bad+=1
    return bad
out={}
for f in sys.argv[1:]:
    out[f.split('/')[-1]] = check(open(f,encoding='utf-8',errors='replace').read())
print(json.dumps(out))
