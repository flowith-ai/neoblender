"""Build a private, offline review. Only complete films with verified PNG checksums qualify."""
import html
import csv
import json
from pathlib import Path
import shutil
import sys
import hashlib
from PIL import Image
from ledger import write


def page(root):
    write(root)
    out = root / 'review'
    out.mkdir(exist_ok=True)
    notes = json.loads((root/'notes.json').read_text()) if (root/'notes.json').exists() else {}
    rows = json.loads((root/'ledger.json').read_text())
    nav, panels, scores = [], [], []
    reuse = any('control' in r for r in rows)
    if reuse and len({r.get('control') for r in rows}) != 1:
        raise ValueError('mixed control batches')
    selected = next((r['scene'] for r in rows if r['candidate']['ok'] and r['cycles']['ok']), 'spring')
    for r in rows:
        key = r['scene']
        info = notes.get(key,{})
        w,h = r['res']
        ok = all(r[k]['ok'] for k in ('cycles','candidate'))
        state = ('通过' if r['score'] else ('未过' if r['score'] is False else ('缺独立参考' if r['status']=='captured' else '未验收'))) if ok else (
            '未完成' if r['status'] != 'pending' else '未采图')
        if r['status'] in ('busy_before_launch','waiting_outside_fifo'):
            state = '候选未领票'
        css = 'good' if ok and r['score'] else 'bad'
        name = r['name']
        rev = r['revision'] or '—'
        active = 'active' if key==selected else ''
        nav.append(f'<button data-id="{key}" class="{active}">{name}</button>')
        stops = [t for t in r['tickets'] if t['name'].endswith('-candidate') and t['limit_ms']]
        failure = ''
        if stops:
            t = stops[0]
            last = t['last']
            if last and float(last[2]) == t['limit_ms'][0]:
                stage = ('底层建树' if last[1].startswith('instanced-blas-') else
                         '路径追踪' if last[1].startswith('wf spp ') else '命令触限')
                failure = f'{stage} · #{int(last[0])} · {float(last[2]):.3f} ms'
        pressure = r.get('pressure', {})
        stop = pressure.get('stop')
        if stop:
            if not failure:
                failure = ('连续慢命令 · ' if '8 consecutive' in (r.get('error') or '') else '') + f"#{stop['i']} · {stop['ms']:.3f} ms"
            failure += ' · ' + html.escape(stop['load_class'])
        if 'expiry' in r:
            expiry = r['expiry']
            failure = f"单票到期 · {expiry['held']:.2f} s"
            if expiry['last']:
                failure += f" · 最后记录 #{expiry['last']['i']}"
        ids, images = [], []
        for side,title in [('cycles','Cycles 5.3'),('candidate','NeoBlender · Metal ' + rev)]:
            src = root / r['batch'] / key / 'capture/round-1' / side / 'frame.png'
            if r[side]['ok']:
                assert r[side]['sha']==hashlib.sha256(src.read_bytes()).hexdigest()
                fn=key+'-'+side+'.webp'
                with Image.open(src) as film:
                    assert film.size == (w,h)
                    rgb=film.convert('RGB')
                    rgb.save(out/fn,lossless=True,method=4)
                    with Image.open(out/fn) as saved:
                        assert saved.convert('RGB').tobytes()==rgb.tobytes()
                img=f'<a href="{fn}" target="_blank" rel="noopener"><img src="{fn}" alt="{name} {title}" width="{w}" height="{h}"></a>'
                ids.append(True)
            else:
                detail = f'<strong>{failure}</strong><br>' if side == 'candidate' and failure else ''
                img=f'<div class="missing"><div style="text-align:center">{detail}无已验收成片</div></div>'
                ids.append(False)
            images.append(f'<figure><figcaption>{title}</figcaption><div class="film" style="aspect-ratio:{w}/{h}">{img}</div></figure>')
        a,b = r['cycles']['linear'],r['candidate']['linear']
        def val(v):
            return '—' if v is None else f'{v:.3f}%'
        def pair(k):
            return val(a.get(k))+' / '+val(b.get(k))
        def flag(x):
            return '✓' if x else '—'
        issue = html.escape(info.get('text',''))
        if pressure:
            issue += (f" 达到 100 ms 的命令共 {pressure['total']} 条，其中被占用 {pressure['busy']} 条，"
                      f"安静时超线 {pressure['quiet']} 条，未能归因 {pressure['unknown']} 条。")
        if 'expiry' in r and (single := r.get('one_row')) and single['count']:
            issue += (f" 单行提交的已记录区间合计 {single['seconds']:.2f} 秒，其中"
                      f" {single['below_count']:,} 条在 10 至 100 ms 之间，共 {single['below_seconds']:.2f} 秒。")
        if r.get('expiry',{}).get('last'):
            event = r['expiry']['last']
            issue += f" 最后记录 {html.escape(event['label'])} · {event['ms']:.3f} ms。"
        stages = [x for x in r['tickets'] if x['limit_ms']]
        if stages:
            t=stages[0]
            label = t['last'][1] if t['last'] and float(t['last'][2])==t['limit_ms'][0] else '未标记'
            issue += ' ' + html.escape(label) + f" · {t['limit_ms'][0]:.3f} ms，已停。"
        if r.get('error') and not issue.strip():
            issue = html.escape(r['error'].split('/')[0][:165])
        controls = []
        boxes = info.get('boxes') or r['boxes'] or [['中心',max(0,w//2-180),max(0,h//2-110),360,220]]
        for i,(label,x,y,u,v) in enumerate(boxes):
            controls.append(f'<button data-box="{x},{y},{u},{v}" class="{("active" if i==0 else "")}">{html.escape(str(label))}</button>')
        zoom = ''
        if any(ids):
            canvases=''.join('<div><canvas></canvas></div>' if side else '<div class="missing">无对应局部</div>' for side in ids)
            zoom=f'<div class="tools"><b>100% 局部</b>{"".join(controls)}<button class="scale">200%</button><output></output></div><div class="crops">{canvases}</div>'
        panels.append(f'<section id="{key}" class="{active}"><div class="line"><strong>{name}</strong><span>{w} × {h}</span><span class="{css}">{state}</span></div><div class="pair">{"".join(images)}</div><p>{issue}</p>{zoom}</section>')
        scores.append(f"""<tr data-id="{key}" class="{active}"><td><button data-id="{key}">{name}</button></td><td>{rev}</td><td>{w} × {h}</td><td>{flag(ids[0])} / {flag(ids[1])}</td><td>{pair('noise_pct')}</td><td>{pair('nrmse_pct')}</td><td>{val(b.get('bias_pct'))}</td><td>{val(b.get('worst_pct'))}</td><td class="{css}">{state}</td><td>{failure or '—'}</td></tr>""")
    focus=root/'work/focus/capture/review.png'
    movie=''
    if focus.is_file():
        shutil.copyfile(focus,out/'focus.png')
        movie='<h2>拉焦 · 逐帧检查</h2><p>'+html.escape(notes.get('motion',''))+'</p><a href="focus.png" target="_blank"><img src="focus.png" alt="拉焦逐帧比较"></a>'
    elif notes.get('motion'):
        movie='<h2>拉焦</h2><p>'+html.escape(notes['motion'])+'</p>'
    chart = root/'BLAS/compare.svg'
    if chart.is_file():
        shutil.copyfile(chart, out/'compare.svg')
        movie += ('<h2>相同网格，不同负载</h2>'
                  '<p>对照使用相同字节、偏移和程序。两张首票出现外部客户端同窗提交，触限即停。'
                  '换到低负载窗口，两组共 68 条命令完成。以下只用于诊断，不计入成片成绩。</p>'
                  '<a href="compare.svg" target="_blank" rel="noopener">'
                  '<img style="width:100%;height:auto;background:white" src="compare.svg" alt="两组相同网格的 13 对命令时长"></a>')
    if reuse:
        ordered = sorted(((r['name'],t) for r in rows for t in r['slow']),
                         key=lambda pair: (pair[1]['load_class']!='安静时超线',-pair[1]['ms']))
        detail = []
        with (out/'commands.csv').open('w',encoding='utf-8-sig',newline='') as f:
            writer=csv.writer(f)
            writer.writerow(['scene','command','gpu_ms','classification','stage'])
            for name,e in ordered:
                writer.writerow([name,e['i'],e['ms'],e['load_class'],e['label']])
                detail.append(f"<tr><td>{name}</td><td>#{e['i']}</td><td>{e['ms']:.3f}</td>"
                              f"<td>{html.escape(e['load_class'])}</td><td>{html.escape(e['label'])}</td></tr>")
        movie += ('<div class="row"><h2>达到 100 ms 的命令</h2><a href="commands.csv" download>下载逐条记录 ↓</a></div>'
                  '<p>先列安静时超线的命令，再按耗时排序。单行耗时按记录的 GPU 时间区间合并去重，'
                  '未记下的短命令不作推算。单票到期前最后一条记录只标识进度。</p>'
                  f'<details open><summary>共 {len(ordered)} 条</summary><div class="scroll" style="max-height:440px">'
                  '<table><thead><tr><th>场景</th><th>命令</th><th>GPU ms</th><th>占用判定</th><th>阶段</th></tr></thead>'
                  f'<tbody>{"".join(detail)}</tbody></table></div></details>')
    version = json.loads((root/'package.json').read_text())['revisions']['candidate'][:8]
    body=Path(__file__).with_name('gallery.html').read_text()
    scope = ('前十景按原清单保留。Speaker 另列，检查接触阴影。')
    limits = 'Neo 单条命令须低于 100 ms'
    if reuse:
        scope = (f"本轮五景的 Cycles 图来自 {rows[0]['control']} 批次。已逐项校验镜头、输入、输出哈希与采样参数。"
                 "被占用表示观测窗口内其他客户端 GPU 时间超过 25%，无法据此认定某个程序导致延迟。"
                 "计数含达到硬停线的命令。")
        limits = '单条 100 ms 记录　／　250 ms 硬停　／　连续 8 条慢命令停止'
    if not any(row['candidate']['ok'] for row in rows):
        body = body.replace('同一机位，逐景看成片', '五景采图记录')
    for k,s in {'SCOPE':scope,'LIMITS':limits,'NAV':''.join(nav),'PANELS':''.join(panels),'ROWS':''.join(scores),'MOVIE':movie,
                'CAPTION':html.escape(notes.get('caption','')),'REV':version}.items():
        body=body.replace('@@'+k+'@@',s)
    shutil.copyfile(root/'scores.csv', out/'scores.csv')
    (out/'index.html').write_text(body)
    print(out, sum(f.stat().st_size for f in out.iterdir() if f.is_file()))


if __name__=='__main__':
    page(Path(sys.argv[1]))
