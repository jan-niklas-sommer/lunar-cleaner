"""E170: reproducible review of proposals against the current read-only Rust sources."""
import argparse, csv, json, re, string, subprocess, sys, tomllib
from pathlib import Path
from PIL import ImageFont

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
KEY=re.compile(r'[a-z][a-z0-9_]*(?:\.[a-z][a-z0-9_]*)+')
IDENT=re.compile(r'[a-z][a-z0-9_]*')
LITERALS=re.compile(r"""//[^\n]*|/\*[\s\S]*?\*/|'(?:\\(?:u\{[^}]+\}|.)|[^'\\\n])'|"(?:\\[\s\S]|[^"\\])*" """.strip())
VAR_TYPES={'text','raw','int','money','decimal0','decimal1','decimal2','decimal3','signed1'}
def decode_literal(s):
    s=re.sub(r'\\\r?\n[ \t]*','',s[1:-1])
    try: return json.loads('"'+s+'"')
    except json.JSONDecodeError: return s
def literals(path):
    text=path.read_text('utf-8')
    text=text.split('#[cfg(test)]')[0]
    return [(decode_literal(m.group()), text.count('\n',0,m.start())+1) for m in LITERALS.finditer(text) if m.group()[0]=='"']

def fields(text):
    seen=set()
    for _,field,fmt,conv in string.Formatter().parse(text):
        if field is None: continue
        if not IDENT.fullmatch(field) or fmt or conv: raise ValueError(f'not a plain named placeholder {field!r}')
        seen.add(field)
    return seen

def render(template,vars,values,lang):
    missing=set(vars)-set(values); extra=set(values)-set(vars)
    if missing or extra: raise ValueError(f'missing variables {sorted(missing)}; extra variables {sorted(extra)}')
    f={}
    for k,t in vars.items():
        v=values[k]
        if t in ('text','raw'):
            if not isinstance(v,str):raise ValueError(f'{k}: invalid text value')
            f[k]=v
        elif t=='int':
            if type(v) is not int:raise ValueError(f'{k}: invalid integer')
            f[k]=str(v)
        else:
            import math
            if type(v) not in (int,float) or not math.isfinite(v):raise ValueError(f'{k}: invalid number')
            if t=='money':
                s=f'{v:,.2f}'
            elif t=='signed1':
                s=f'{v:+.1f}'
            elif t.startswith('decimal'):
                s=f'{v:.{int(t[-1])}f}'
            else:raise ValueError(f'{k}: unexpected type {t}')
            f[k]=s if lang=='en' else s.translate(str.maketrans(',.','.,'))
    return template.format_map(f)
def stress_value(kind,key):
    if key=='unit':return ' pro m'
    if kind=='text':
        return 'Doppelter Unkrautbrenner' if key in ('name','item','title','tool') else 'Verbleibendes Schichtprofil'
    if kind=='raw':
        return {'code':'AB12CD34','port':'65535','cause':'connection timed out','error':'invalid path','dist':'2,40 km','depth':'0,50 m','volume':'12,345 m³'}.get(key,'32.750 m²')
    if kind=='int':return 99999
    return 12500.125
def main(argv=None):
    p=argparse.ArgumentParser(__doc__)
    p.add_argument('--repo',type=Path,default=REPO)
    p.add_argument('--out',type=Path)
    p.add_argument('--catalog',type=Path,default=HERE/'catalog.toml')
    a=p.parse_args(argv); root=a.repo.resolve()
    data=tomllib.loads(a.catalog.read_text('utf-8-sig'))
    assert data.get('schema')==1
    errors=[]; mapped=[]; seen=set(); cache={}; indexed={}; widths=[]
    font=ImageFont.truetype(str(root/'assets/fonts/FiraSans-Regular.ttf'),17)
    prod=root/'src/ui/locale.rs'
    e120=prod.exists()
    if e120:
        # Never silently create competing keys; reconcile against core's active file.
        errors.append('E120 locale.rs exists: reconcile proposed key mapping with active keys before approval')
    for r in data['messages']:
        k=r['key']; vars=r['variables']; src=r['source_path']; loc=r['source_text']
        if k in seen or not KEY.fullmatch(k):errors.append(f'{k}: duplicate/invalid stable key')
        seen.add(k)
        if src not in cache:cache[src]=literals(root/src)
        matches=[n for literal,n in cache[src] if literal==loc]
        if not matches:errors.append(f'{k}: exact source literal missing: {src}: {loc!r}')
        indexed.setdefault(src,set()).add(loc)
        for t in vars.values():
            if t not in VAR_TYPES:errors.append(f'{k}: unknown variable type {t}')
        try:
            for lang in ('de','en'):
                if fields(r[lang])!=set(vars): errors.append(f"{k}/{lang}: template variables {sorted(fields(r[lang]))} != declared {sorted(vars)}")
                vals={n:stress_value(t,n) for n,t in vars.items()}
                result=render(r[lang],vars,vals,lang)
                if vars:
                    absent=vals.copy(); absent.pop(next(iter(absent)))
                    try:render(r[lang],vars,absent,lang)
                    except ValueError:pass
                    else:errors.append(f'{k}/{lang}: missing-var test failed')
                    try:render(r[lang],vars,{**vals,'__invalid':'bad'},lang)
                    except ValueError:pass
                    else:errors.append(f'{k}/{lang}: extra-var test failed')
                if r['control']:
                    # Logical pixels at production Body font size 17; 28px button horizontal
                    # padding + 24px icon budget for tabs + 12px gap. Width audit is in
                    # addition to real Bevy geometry/screenshot review, not a substitute.
                    needed=font.getlength(result)+28+(36 if '.tab.' in k else 0)
                    limit=r['max_control_px']
                    widths.append({'key':k,'lang':lang,'label':result,'logical_px_needed':round(needed,2),'limit':limit})
                    if needed>limit:errors.append(f'{k}/{lang}: required {needed:.1f}px exceeds {limit}px control budget')
        except ValueError as ex:errors.append(f'{k}: {ex}')
        mapped.append({'key':k,'context':r['context'],'source':src,'lines':matches,'source_text':loc,'de':r['de'],'en':r['en'],'variables':vars})
    # Surface remaining candidates rather than claim this is the all-game catalog: some are
    # diagnostic/internal strings or format fragments; a future E120 migration must classify.
    candidates=[]
    for src,ls in cache.items():
        for literal,n in ls:
            if literal not in indexed[src] and len(literal)>5 and (
                re.search(r'[äöüÄÖÜß]',literal) or re.search(r'[A-Za-z]{3,} [A-Za-z]{3,}',literal)
            ) and not literal.startswith(('audio/','models/','ui/')):
                candidates.append({'source':src,'line':n,'text':literal})
    report={
        'schema':1,'scope':'proposal only: onboarding, co-op, shop, HUD, catalog display names',
        'revision':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),
        'active_e120_source_present':e120,'key_count':len(mapped),'matched_key_count':sum(bool(x['lines']) for x in mapped),
        'errors':errors,'keys':mapped,'longest_controls':sorted(widths,key=lambda w:w['logical_px_needed'],reverse=True),
        'remaining_candidate_literals':candidates,
        'verification_limits':'Source scan is a lexical anchor audit, not a complete Rust AST or a substitute for native layout. Preformatted raw quantities/codes must remain unchanged.'
    }
    if a.out:
        a.out.parent.mkdir(parents=True,exist_ok=True)
        a.out.write_text(json.dumps(report,indent=2,ensure_ascii=False)+'\n','utf-8')
    print(f'E170: {report["matched_key_count"]}/{len(mapped)} exact source anchors; {len(widths)} control budgets; {len(candidates)} remaining candidates; {len(errors)} errors')
    for err in errors:print(err)
    return 1 if errors else 0
if __name__=='__main__':raise SystemExit(main())
