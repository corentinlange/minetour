"""What the scripts that make blocks share: small pictures drawn pixel by
pixel, letters of 3 by 5, PNG and JSON files, and a block's files.
"""
import json
import struct
import zlib

SIZE = 16
CLEAR = (0, 0, 0, 0)
FACINGS = {"north": 0, "east": 90, "south": 180, "west": 270}
LETTERS = {
    "A": "010101111101101", "B": "110101110101110", "C": "011100100100011", "E": "111100110100111",
    "G": "011100101101011", "H": "101101111101101", "I": "111010010010111", "K": "101101110101101",
    "L": "100100100100111", "O": "010101101101010", "P": "110101110100100", "R": "110101110101101",
    "S": "011100010001110", "T": "111010010010010", "U": "101101101101111", " ": "000000000000000",
    "0": "111101101101111", "1": "010110010010111", "2": "110001010100111", "4": "101101111001001",
    "6": "011100111101111", "8": "111101111101111",
}
# Five wide, for the letters three columns can't hold.
WIDE = {"M": "1000111011101011000110001", "N": "1000111001101011001110001"}


def rgb(value):
    return (value >> 16, value >> 8 & 255, value & 255, 255)


def shade(colour, by):
    return tuple(max(0, min(255, round(c * by))) for c in colour[:3]) + (255,)


class Picture:
    def __init__(self, colour=CLEAR, width=SIZE, height=SIZE):
        self.width, self.height = width, height
        self.rows = [[colour] * width for _ in range(height)]

    def put(self, x, y, colour):
        if 0 <= x < self.width and 0 <= y < self.height:
            self.rows[y][x] = colour

    def box(self, x0, y0, x1, y1, colour):
        for y in range(y0, y1):
            for x in range(x0, x1):
                self.put(x, y, colour)

    def frame(self, x0, y0, x1, y1, colour):
        self.box(x0, y0, x1, y0 + 1, colour)
        self.box(x0, y1 - 1, x1, y1, colour)
        self.box(x0, y0, x0 + 1, y1, colour)
        self.box(x1 - 1, y0, x1, y1, colour)

    def write(self, text, x, y, colour):
        for letter in text:
            rows = WIDE.get(letter) or LETTERS[letter]
            wide = len(rows) // 5
            for n, on in enumerate(rows):
                if on == "1":
                    self.put(x + n % wide, y + n // wide, colour)
            x += wide + 1

    def grain(self, amount, seed=1):
        """A little noise, so that flat colours don't look like plastic."""
        for y, row in enumerate(self.rows):
            for x, colour in enumerate(row):
                if colour[3]:
                    h = (x * 73856093 ^ y * 19349663 ^ seed * 83492791) & 0xFFFF
                    h = (h * 2654435761 >> 8) & 0xFF
                    row[x] = shade(colour, 1 + (h / 127.5 - 1) * amount)[:3] + (colour[3],)
        return self

    def part(self, x0, width):
        out = Picture(width=width, height=self.height)
        out.rows = [row[x0:x0 + width] for row in self.rows]
        return out


def width_of(text):
    return sum((len(WIDE.get(c) or LETTERS[c]) // 5) + 1 for c in text) - 1


def png(picture):
    raw = b"".join(b"\0" + b"".join(bytes(p) for p in row) for row in picture.rows)

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", picture.width, picture.height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def cuboid(start, end, faces, **more):
    """A model's element. `faces`: a texture for every face, or a dict of
    face (or "side", "*") to texture or (texture, uv)."""
    if not isinstance(faces, dict):
        faces = {"*": faces}
    out = {}
    for face in ("north", "south", "west", "east", "up", "down"):
        side = "side" if face not in ("up", "down") else None
        what = faces.get(face, faces.get(side, faces.get("*")))
        if what is None:
            continue
        texture, uv = what if isinstance(what, tuple) else (what, None)
        out[face] = {"texture": f"#{texture}"}
        if uv:
            out[face]["uv"] = uv
        edge = {
            "north": start[2] <= 0, "south": end[2] >= 16, "west": start[0] <= 0,
            "east": end[0] >= 16, "up": end[1] >= 16, "down": start[1] <= 0,
        }[face]
        if edge and "rotation" not in more:
            out[face]["cullface"] = face
    return {"from": list(start), "to": list(end), **more, "faces": out}


class Mod:
    """Where one mod's files go."""

    def __init__(self, root, name):
        self.name = name
        self.assets = root / "both" / name / "assets" / name
        self.data = root / "both" / name / "data" / name

    def json(self, path, value):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    def texture(self, path, picture):
        path = self.assets / "textures" / f"{path}.png"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(png(picture))

    def model(self, path, textures, elements, particle=None, **more):
        textures = {k: v if ":" in v else f"{self.name}:{v}" for k, v in textures.items()}
        textures["particle"] = textures[particle or next(iter(textures))]
        self.json(self.assets / "models" / f"{path}.json",
                  {"parent": "minecraft:block/block", **more, "textures": textures, "elements": elements})

    def lang(self, names):
        for n, language in enumerate(("fr_fr", "en_us")):
            self.json(self.assets / f"lang/{language}.json", {k: v[n] for k, v in sorted(names.items())})


def shapes(boxes, facing=True):
    """`boxes` (in pixels, facing north) turned to each facing, as a block
    declares its shapes."""
    def turned(b, turns):
        for _ in range(turns):
            x0, y0, z0, x1, y1, z1 = b
            b = (16 - z1, y0, x0, 16 - z0, y1, x1)
        return [v / 16 for v in b]

    if not facing:
        return {"default": [turned(b, 0) for b in boxes]}
    return {"properties": ["facing"],
            "values": {f: [turned(b, n) for b in boxes] for n, f in enumerate(FACINGS)}}
