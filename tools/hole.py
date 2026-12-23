"""清掉去背漏掉的封閉白塊：python tools/hole.py 名稱 x y（輸出圖座標，點在白塊內）"""
import sys
import numpy as np
from PIL import Image
from scipy import ndimage as nd

name, x, y = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
path = f"assets/chara/{name}.webp"
px = np.asarray(Image.open(path).convert("RGBA")).copy()
label, _ = nd.label((px[..., :3].min(-1) > 236) & (px[..., 3] > 0))
assert label[y, x], "這一點不是白色"
hole = nd.binary_dilation(label == label[y, x], iterations=1)
# 外圍一圈混了紙白，依亮度轉成透明度。
edge = nd.binary_dilation(hole, iterations=2) & ~hole
px[edge, 3] = np.minimum(px[edge, 3], 255 - px[edge, :3].min(-1))
px[hole, 3] = 0
Image.fromarray(px).save(path, quality=90, method=6)
print("清除像素", int(hole.sum()))
