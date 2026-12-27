"""Проверка всех доступных размеров на бумаге после повторного чтения DWG."""
import os
import sys
import re
import subprocess
import xml.etree.ElementTree as ET
from pathlib import Path
import ezdxf

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from signs import check,run
from compatibility import wait_graphics

out = Path(os.environ["SPDS_QA_OUTPUT"])
# номер формата, книжный и альбомный индексы, размеры и кратности
catalog = [
    (4,1,9,210,297,3,[630,841,1051,1261,1471,1682,1892]),
    (3,5,0,297,420,3,[891,1189,1486,1783,2080]),
    (2,6,2,420,594,3,[1261,1682,2102]),
    (1,7,3,594,841,3,[1783,2378]),
    (0,8,4,841,1189,2,[1682,2523]),
]


def check_borders(svg, width, height, index, multiple):
    # В API 106 каждая полоса — залитый четырёхугольник с обводкой 0,1 pt.
    paths = svg.findall(".//{http://www.w3.org/2000/svg}path")
    bands = []
    for path in paths:
        if path.get("stroke") != "none" or path.get("fill") != "#000000":
            continue
        coords = list(map(float, re.findall(r"-?\d+\.?\d*", path.get("d"))))
        x, y = coords[::2], coords[1::2]
        bands.append((min(x), min(y), max(x), max(y)))
    assert len(bands) == 8, bands
    left, top = (5,20) if index == 9 and multiple == 1 else (20,5)
    for i, (l,t,r,b,weight) in enumerate([(0,0,width,height,0.15), (left,top,width-5,height-5,0.60)]):
        a = (weight - 25.4/720) / 2
        expected = [(l-a,b-a,r+a,b+a), (l-a,t-a,r+a,t+a),
                    (l-a,t+a,l+a,b-a), (r-a,t+a,r+a,b-a)]
        for actual, rect in zip(bands[i*4:i*4+4],expected):
            assert all(abs(p-q)<0.001 for p,q in zip(actual,rect)), (actual,rect)


def check_output(act, layout, name, w, h, index, multiple, fv):
    wait_graphics(act)
    svg=out/(name+".svg")
    act("plot",layout=layout,path=str(svg))
    root=ET.parse(svg).getroot()
    assert root.attrib["viewBox"]==f"0 0 {w} {h}",root.attrib
    check_borders(root,w,h,index,multiple)
    label=f"Формат А{fv}"+(f"х{multiple}" if multiple!=1 else "")
    assert label in [e.text for e in root.iter("{http://www.w3.org/2000/svg}text")],name
    wait_graphics(act)
    pdf=out/(name+".pdf")
    act("plot",layout=layout,path=str(pdf))
    info=subprocess.check_output(["pdfinfo",str(pdf)]).decode(errors="replace")
    dims=re.search(r"Page size:\s+([0-9.]+) x ([0-9.]+) pts",info)
    assert dims,info
    size_mm=[float(v)*25.4/72 for v in dims.groups()]
    assert max(abs(size_mm[0]-w),abs(size_mm[1]-h))<0.01,(name,size_mm)


def scenario(fresh,act,start,field,submit,point,save,model,plot,edit,grips,verify,clear):
    count=0
    for fv, portrait, landscape, short, long, first, widths in catalog:
        for multiple, x, y in [(1,short,long)]+[(m,long,size) for m,size in enumerate(widths,first)]:
            for index,w,h in [(portrait,x,y),(landscape,y,x)]:
                name=f"QA-{fv}x{multiple}-{w}x{h}"
                fresh(Path(os.environ["SPDS_FORMATS_BASE"]))
                act("layout_activate",name="Layout1")
                assert start("FRAME")["sync_page"]["Bool"]
                submit(f"size={index}",f"multiple={multiple-1}","type=4")
                fresh(save(name+".dwg",settle=True))
                act("layout_activate",name="Layout1")
                doc=ezdxf.readfile(save(name+".dxf",settle=True))
                tab=doc.layouts.get("Layout1")
                page=tab.dxf_layout.dxf
                assert (page.paper_width,page.paper_height)==(x,y),name
                assert page.plot_rotation==int(w>h),name
                assert page.scale_numerator==page.scale_denominator==1
                assert tuple(doc.header["$PLIMMAX"])[:2]==(w,h) and tuple(doc.header["$PLIMMIN"])[:2]==(0,0), name
                assert not page.current_style_sheet or page.current_style_sheet.lower()!="ocad.ctb",name
                assert tuple(page.limmin) == (0,0,0) and tuple(page.limmax)==(w,h,0), (name,page.limmin,page.limmax)
                frame,=tab.query("LWPOLYLINE")
                assert list(frame.get_points("xy"))==[(0,0),(0,h),(w,h),(w,0),(0,0)],name
                raw=frame.get_extension_dict()["spds.net.format"].tags[0].value
                assert f"|fv{fv}|or{int(w>h)}|mt{multiple}|" in raw,raw
                check_output(act, "Layout1", name, w, h, index, multiple, fv)
                count+=1
                print(name,"OK",flush=True)
    assert count==48
    print(count,"размеров и ориентаций OK",flush=True)


if __name__=="__main__":
    out.mkdir(parents=True,exist_ok=False)
    run(lambda p,t: check(p,t,scenario))
