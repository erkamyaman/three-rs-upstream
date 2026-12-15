"""Prepare the pinned webgpu_loader_materialx page. Requires Python 3 and Node.

Run THREE_JS_DIR=/path/to/three.js python3 tools/prepare-materialx.py.
This downloads the 12 upstream documents and ten images once (19 MB).
The browser page follows main. Here we pin a commit and check every download.
Only XML resolution and MikkTSpace run offline. Rust evaluates the graphs.
"""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.request import urlopen
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
EXAMPLES = Path(os.environ.get("THREE_JS_DIR", Path.home() / "src/vendor/three.js")) / "examples"
OUT = ROOT / "target/materialx"
REV = "0cea7c652bf29b85401724e179c798a15dfa7389"
BASE = f"https://raw.githubusercontent.com/AcademySoftwareFoundation/MaterialX/{REV}/resources/"
DIGESTS = {
    "Images/brass_color.jpg": "993c2ed9106078e13910128d5e4ff283a12cc794c666b03bc0e4f647cd539b93",
    "Images/brass_roughness.jpg": "e188527e8a183d7acc025bcf21fdab89b757f52552e71064eb67024ffcecbac5",
    "Images/brick_base_gray.jpg": "4a228efc9f4a42a4c23d71ab3b880a3beb26f9f403208122b855de05e9022dee",
    "Images/brick_dirt_mask.jpg": "e79dcea61a6749b6218931e657fc0f4da797b6eda9ad21fa51664d44ddcac18d",
    "Images/brick_mask.jpg": "6e5f17a754e9b8757c4082b82324cc9fdd4c13cb5d7afce645f61be27369de1a",
    "Images/brick_normal.jpg": "9f9be6b8eb54c50c0c875762e9493c8672f3a62b89bef4635ac3868debf7f55d",
    "Images/brick_roughness.jpg": "00cd23d5d58729039dc00e73169fafaf9bae32472d3ea415abc2c4dbe5246f81",
    "Images/brick_variation_mask.jpg": "c47ada764251a3d5ae665d2e497d56e0a812e65b61c68f30dfdaa63147d7458e",
    "Images/wood_color.jpg": "7413bbcd8ea3cc33f520283d9c6bc7b8a13f1f9bb94d265bd0a1910e22e2ce27",
    "Images/wood_roughness.jpg": "e9e2e9797ad619b8e24c589d9379a16538a0ba34d5944e436bd6f0c33992f0f3",
    "standard_surface_brass_tiled.mtlx": "3ba391bed171adf7fd57d89b5c7b1e5aea327fd7f852117ed321dca7ac6f8b7a",
    "standard_surface_brick_procedural.mtlx": "7b1522978a4892797ba6f4ccc7f7bbb5f3e758d146a5a79da92dc7e1ec676c4d",
    "standard_surface_carpaint.mtlx": "84edf9a9cd8c8c1bd0c8f2cc5e5b29ea5510036343230e711a2aa3c95489fce7",
    "standard_surface_chrome.mtlx": "63305516d30abb05a189a61b7eaafe2305cdfe95f74d12983b301b54d27d704f",
    "standard_surface_copper.mtlx": "edb2a1664a9be04a1a087b1fca97c593ce3a7a2eea81fba14fc16e0cf65d12bd",
    "standard_surface_gold.mtlx": "86c5831e168fab275dd4c1a22e79a82e486c2dde085a7fbcb0d7e6763448eabb",
    "standard_surface_jade.mtlx": "1a9aa2fa929a6af44e985ab942c73645987ca83c4a3af1bad9dd7f2a9197661b",
    "standard_surface_marble_solid.mtlx": "d62fb00987985345f6edb80279c58d53199f09927a8f3937da1f994e5be21c6c",
    "standard_surface_metal_brushed.mtlx": "03c0a45c86c1aebd8a59fcecdc8985c4983f54224c3ac161ca88ce638571ee38",
    "standard_surface_plastic.mtlx": "5803e4dff56a5f1a99b28b5219389b358fa67fb8d39ed81ba0ae6c3e57bf5e9d",
    "standard_surface_velvet.mtlx": "29ebadf656f1d193440b609a907bf533101b3ea5c0354c703db65bb67dc73ac7",
    "standard_surface_wood_tiled.mtlx": "93e826aa7af07453d6ce03ab57b9e12c6649cb444f3eb924d4dec76353cc57a0",
}


def verified(path, digest):
    data = path.read_bytes()
    if sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected content in {path}. Check the three.js revision (5f610f5).")
    return data


def download(name):
    digest = DIGESTS[name]
    path = OUT / name
    if not path.exists():
        remote = name if name.startswith("Images/") else "Materials/Examples/StandardSurface/" + name
        with urlopen(BASE + remote, timeout=45) as response:
            data = response.read(6_000_000)
        if sha256(data).hexdigest() != digest:
            raise ValueError(f"Unexpected MaterialX file {name}")
        path.write_bytes(data)
    return verified(path, digest)


def resolve(name, document):
    """Resolve input defaults and graph links in dependency order."""
    root = ET.fromstring(document)
    if root.tag != "materialx":
        raise ValueError(name)
    nodes, ids, visiting = [], {}, set()

    def child(scope, key):
        result, = [node for node in scope if node.get("name") == key]
        return result

    def link(scope, port):
        if "interfacename" in port.attrib:
            return link(scope, child(scope, port.attrib["interfacename"]))
        if "nodegraph" in port.attrib:
            graph = child(root, port.attrib["nodegraph"])
            return link(graph, child(graph, port.attrib["output"]))
        if "value" in port.attrib:
            value = port.attrib["value"]
            if port.get("type") == "filename":
                if "Images/" + value in DIGESTS:
                    value = "Images/" + value
                elif value.startswith("../textures/brick_"):
                    value = value[3:]
                elif value == "resources/Images/grid.png":
                    value = "materialx/" + value
                else:
                    raise ValueError(f"Unexpected image {value}")
                return {"path": value, "srgb": port.get("colorspace") == "srgb_texture"}
            numbers = [float(v) for v in value.split(",")]
            return numbers[0] if len(numbers) == 1 else numbers
        node = child(scope, port.attrib["nodename"])
        if node in visiting:
            raise ValueError(f"Cycle in {name}")
        if node not in ids:
            visiting.add(node)
            inputs = {p.attrib["name"]: link(scope, p) for p in node.findall("input")}
            visiting.remove(node)
            ids[node] = len(nodes)
            nodes.append({"op": node.tag, "type": node.get("type"), "inputs": inputs})
        return {"ref": ids[node], "out": port.get("output", "")}

    material, = root.findall("surfacematerial")
    ports = {p.attrib["name"]: link(root, p) for p in material.findall("input")}
    return {"name": name, "nodes": nodes, "ports": ports}


def main():
    (OUT / "Images").mkdir(parents=True, exist_ok=True)
    html = verified(EXAMPLES / "webgpu_loader_materialx.html", "a8f89f756bb59afeffc6e850459c4f0f43b0d5d9567f0ae373fa0e98e6cc80ab")
    samples = re.findall(r"^\s*'([a-z0-9_]+\.mtlx)'", html.decode(), re.MULTILINE)
    if len(set(samples)) != 37 or len(samples) != 37:
        raise ValueError("Unexpected MaterialX sample list")
    for name in DIGESTS:
        if name.startswith("Images/"):
            download(name)
    graphs = [resolve(name, download(name) if name in DIGESTS else
                      (EXAMPLES / "materialx" / name).read_bytes()) for name in samples]
    data = json.dumps(graphs, separators=(",", ":"), sort_keys=True, allow_nan=False).encode()
    if sha256(data).hexdigest() != "321cf4c04c23cc39e9788f71b22ef0e6d53dae34a64174c15411ac1825ca17b2":
        raise ValueError("The resolved MaterialX graphs differ from three.js 5f610f5")
    print("MaterialX graphs", len(graphs), sha256(data).hexdigest())
    verified(EXAMPLES / "models/gltf/ShaderBall.glb", "0f99ab2ffc65b6f1972fca3958ad4cbcea90f1a6a3db6c35b20ae947f3b573d2")
    verified(EXAMPLES / "jsm/libs/mikktspace.module.js", "2fa448b227e31f2786b81d4ceef6ae802951b61a0787e137e3baeed31e47887e")
    tangents = OUT / "tangents.bin"
    subprocess.run(["node", ROOT / "tools/prepare-materialx-tangents.mjs", EXAMPLES, tangents], check=True)
    verified(tangents, "8c552f47bdf788541b7d83154d59eb626fc429dd07133636458b5784d7618d81")
    (OUT / "materials.json").write_bytes(data)
    print("Prepared", OUT)


if __name__ == "__main__":
    main()
