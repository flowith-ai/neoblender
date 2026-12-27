"""Build an offline Studio review containing only checksum-verified PNGs."""
from pathlib import Path
import hashlib
import html
import json
import shutil
import sys
from PIL import Image


def read(path):
    return json.loads(path.read_text())


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def panels(base, cap, scene):
    if scene == 'monster':
        for name, title, batch in [('old','上周版','pair16'), ('new','修改前','pair16'), ('fixed','修复版',f'fixed{cap}')]:
            if cap != 16 and name != 'fixed':
                continue
            directory = base/batch/name
            if not (directory/'summary.json').exists():
                continue
            path = directory/'summary.json'
            doc = read(path)
            if (directory/'image-only.json').exists():
                doc = read(directory/'image-only.json')
                assert doc['raw_summary_sha256'] == sha(path)
            if doc['status'] not in ('captured','image_only'):
                continue
            assert doc['settings']['spp'] == cap and doc['guard']['rt']
            label = f"{title} · {doc['revision'][:8]} · {cap} spp"
            if doc.get('contested'):
                label += ' · 受干扰'
            yield name, label, directory/'frame.png', doc['png_sha256']
    else:
        directory = base/f'fixed{cap}'/scene/'capture'
        if (directory/'summary.json').exists():
            doc = read(directory/'summary.json')
            if doc['status']=='captured':
                row, = doc['rounds']
                frame = row['arms']['candidate']
                assert doc['cap'] == cap and frame['status']=='captured'
                label = f'修复版 · {cap} spp 上限'
                if frame.get('contested'):
                    label += ' · 受干扰'
                yield 'fixed', label, directory/'round-1/candidate/frame.png', frame['png_sha256']


def make(root):
    reference = root.parent/'Studio-3'
    scenes = {r['scene']:r for r in read(reference/'ledger.json')}
    notes = read(reference/'notes.json')
    nav, sections, files = [], [], {}
    output = root/'review'
    output.mkdir(exist_ok=True)
    counts = {16:0,96:0}
    for cap in [16, 96]:
        for key in ['monster','spring','phone_dark','classroom','junk-shop']:
            r = scenes[key]
            w,h = r['res']
            arms = list(panels(root, cap, key))
            if not arms:
                continue
            if any(a[0]=='fixed' for a in arms):
                counts[cap] += 1
            if cap == 96:
                assert r['cycles']['ok']
                arms.insert(0, ('cycles', f"Cycles 5.3 · {r['cap']} spp 上限", reference/r['batch']/key/'capture/round-1/cycles/frame.png', r['cycles']['sha']))
            panel_id = key + str(cap)
            title = f"{r['name']} · {cap}"
            nav.append(f'<a href="#{panel_id}">{title}</a>')
            imgs, crops = [], []
            for role,label,src,expected in arms:
                assert expected and sha(src)==expected
                with Image.open(src) as image:
                    assert image.size == (w,h)
                    image.verify()
                dst = f"{panel_id}-{role}.png"
                shutil.copyfile(src,output/dst)
                assert sha(output/dst) == expected
                files[dst] = dict(sha256=expected, title=label)
                link = f'<a href="{dst}" target="_blank" rel="noopener"><img width="{w}" height="{h}" src="{dst}" alt="{title} {label}"></a>'
                imgs.append(f'<figure><figcaption>{label}</figcaption>{link}</figure>')
            for label,x,y,cw,ch in notes[key]['boxes']:
                assert 0 <= x <= w-cw and 0 <= y <= h-ch
                cells = []
                for role,sub,src,digest in arms:
                    dst = f"{panel_id}-{role}.png"
                    view = f'<div class="window" style="width:{cw}px;height:{ch}px;background-image:url({dst});background-size:{w}px {h}px;background-position:-{x}px -{y}px"></div>'
                    cells.append(f'<figure><figcaption>{sub}</figcaption>{view}</figure>')
                crops.append(f'<h3>{html.escape(label)} <small>100% · {cw} × {ch} · x {x} / y {y}</small></h3><div class="crops">{"".join(cells)}</div>')
            caution = '仅检查成图和局部。' if cap==16 else '沿用同机位的原批次 Cycles 对照。'
            if cap==96 and r['cap']!=96:
                caution += '两侧采样上限不同。'
            sections.append(f'<section id="{panel_id}"><h2>{r["name"]} <small>{w} × {h} · {cap} spp 上限</small></h2><p>{caution} 点击整图可查看原始 PNG。</p><div class="films">{"".join(imgs)}</div>{"".join(crops)}</section>')
    assert sections
    header = f'修复版完成 {counts[16]}/5 景 · 16 spp　　{counts[96]}/5 景 · 96 spp'
    content = """<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>NeoBlender · Studio 成图检查</title>
<style>
*{box-sizing:border-box}html{background:#121416;color:#f4f1ec;font:15px/1.6 -apple-system,BlinkMacSystemFont,"PingFang SC",sans-serif}
body{margin:0 auto;max-width:1540px;padding:26px clamp(14px,4vw,54px) 10vh}header{color:#ffc182;letter-spacing:.14em;font-weight:600}h1{font-size:clamp(20px,2.8vw,32px);margin:.2em 0}
h2{font-size:25px;margin:24px 0 2px}h3{margin:26px 0 0;font-size:18px}p{color:#b5bbc0;margin:0 0 14px}small{font-size:14px;color:#a3adb7;font-weight:400}nav{display:flex;gap:7px;flex-wrap:wrap;margin:16px 0 24px}
nav a{padding:7px 15px;border-radius:8px;background:#252a30;text-decoration:none;color:#e8eaf0}nav a[aria-current=true]{background:#fac388;color:#171717}
section{display:none;border-top:1px solid #333b43}section:first-of-type{display:block}.films,.crops{display:flex;gap:14px;overflow:auto}figure{margin:0}figcaption{font-size:14px;color:#e3d8c8;padding:6px 0}
.films figure{flex:1 1 0;min-width:0;max-width:1080px}.films img{display:block;width:100%;height:auto}.window{background-repeat:no-repeat}.crops figure{flex:none}.crops{padding-bottom:12px}.crops figcaption{max-width:200px}
@media(max-width:760px){.films{display:block}.films figure{margin-bottom:15px}.crops{gap:8px}small{display:block}}
</style><header>NEOBLENDER　/　METAL　　PR 72</header>"""
    content += f'<h1>{header}</h1><p>Apple M5 Max · 硬件光追 · 不计时。上周版和修改前的对照不计入修复版张数。局部按源图像素显示，窄屏可横向滑动。</p><nav>{"".join(nav)}</nav>{"".join(sections)}'
    notes_path = root/"review_notes.json"
    if notes_path.exists():
        notes = read(notes_path)
        lead = html.escape(notes["lead"])
        note = ''.join('<p>'+html.escape(t)+'</p>' for t in notes["detail"])
        content = content.replace('<nav>', '<div class="notice">'+lead+'</div><nav>', 1)
        content = content.replace('</style>', '.notice{border-left:3px solid #fac388;background:#252a30;padding:10px 15px;margin:18px 0}footer{margin-top:30px;border-top:1px solid #333b43}footer p{max-width:86ch}</style>', 1)
        content += '<footer><h2>读图说明</h2>'+note+'</footer>'
    content += """<script>function show(){const panels=Array.from(document.querySelectorAll('section'));const id=panels.find(p=>p.id===location.hash.slice(1))?.id||panels[0].id;panels.forEach(p=>p.style.display=p.id===id?'block':'none');document.querySelectorAll('nav a').forEach(a=>a.setAttribute('aria-current',a.hash.slice(1)===id));window.scrollTo(0,0)}addEventListener('hashchange',show);show()</script></html>"""
    (output/'index.html').write_text(content)
    (root/'images.json').write_text(json.dumps(files,ensure_ascii=False,indent=2)+'\n')
    print(header, len(files), "verified PNGs")


if __name__ == '__main__':
    make(Path(sys.argv[1]))
