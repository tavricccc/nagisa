"""把白底立繪去背並縮成島上使用的尺寸。

用法：python tools/cutout.py <isnet-anime.onnx> <來源資料夾> <輸出資料夾> 名稱=檔名 [名稱=檔名 …]
需要 onnxruntime、numpy、scipy、pillow。畫面內容不重繪，只算透明度。
"""
import sys
import numpy as np
import onnxruntime as ort
from PIL import Image
from scipy import ndimage as nd

Image.MAX_IMAGE_PIXELS = None
WORK_H, OUT_H = 1800, 1200


def matte(net, im):
    """動漫分割模型給的粗略前景機率。"""
    s = 1024 / max(im.size)
    small = im.resize((round(im.width * s), round(im.height * s)), Image.LANCZOS)
    box = Image.new("RGB", (1024, 1024), "white")
    at = ((1024 - small.width) // 2, (1024 - small.height) // 2)
    box.paste(small, at)
    x = np.asarray(box, np.float32) / 255 - np.array([0.485, 0.456, 0.406], np.float32)
    m = net.run(None, {net.get_inputs()[0].name: x.transpose(2, 0, 1)[None]})[0][0, 0]
    m = (m - m.min()) / (np.ptp(m) + 1e-6)
    m = Image.fromarray(m[at[1]:at[1] + small.height, at[0]:at[0] + small.width])
    return np.asarray(m.resize(im.size, Image.BICUBIC))


def cut(net, path):
    im = Image.open(path)
    im = im.resize((round(im.width * WORK_H / im.height), WORK_H), Image.LANCZOS)
    if im.mode == "RGBA" and np.asarray(im)[..., 3].min() == 0:
        return im
    im = im.convert("RGB")
    rgb = np.asarray(im, np.float32)
    m = matte(net, im)
    border = np.concatenate([rgb[:12].reshape(-1, 3), rgb[:, :6].reshape(-1, 3), rgb[:, -6:].reshape(-1, 3)])
    paper = np.median(border, 0)
    dist = np.abs(rgb - paper).max(-1)
    label, n = nd.label(dist < 13)
    ids = np.arange(1, n + 1)
    outside = np.setdiff1d(np.unique(np.concatenate([label[0], label[-1], label[:, 0], label[:, -1]])), [0])
    size, conf = nd.sum_labels(np.ones_like(m), label, ids), nd.mean(m, label, ids)
    holes = ids[(size > 60) & (conf < 0.75)]
    bg = np.isin(label, np.union1d(outside, holes)) & (m < 0.93)
    bg |= m < 0.06
    # 邊緣兩像素內：把混進線稿的紙色解出來，避免白邊。
    fg_ref = nd.maximum_filter(dist, 5)
    alpha = np.where(bg, 0, 1).astype(np.float32)
    band = nd.binary_dilation(bg, iterations=2) & ~bg
    a = np.clip(dist / np.maximum(fg_ref * 0.9, 30), 0.0, 1)
    alpha[band] = a[band]
    color = np.where(alpha[..., None] > 0.02, (rgb - (1 - alpha[..., None]) * paper) / np.maximum(alpha[..., None], 0.02), rgb)
    # 去掉飛散的小碎點
    label, n = nd.label(alpha > 0.1)
    size = nd.sum_labels(np.ones_like(alpha), label, np.arange(1, n + 1))
    alpha[np.isin(label, np.flatnonzero(size < 90) + 1)] = 0
    return Image.fromarray(np.dstack([np.clip(color, 0, 255), alpha * 255]).round().astype(np.uint8), "RGBA")


def main():
    model, src, dst, *jobs = sys.argv[1:]
    net = ort.InferenceSession(model, providers=["CPUExecutionProvider"])
    for job in jobs:
        name, file = job.split("=")
        im = cut(net, f"{src}/{file}")
        im = im.crop(im.getchannel("A").point(lambda v: 255 * (v > 20)).getbbox())
        im = im.resize((round(im.width * OUT_H / im.height), OUT_H), Image.LANCZOS)
        im.save(f"{dst}/{name}.webp", quality=90, method=6)
        print(name, im.size, flush=True)


main()
