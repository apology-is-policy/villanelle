"""Check the first-byte dispatch and interior-byte invariant for every scalar."""
histogram = [0] * 5
for scalar in range(0x110000):
    if 0xD800 <= scalar <= 0xDFFF:
        continue
    encoded = chr(scalar).encode("utf-8")
    first = encoded[0]
    width = 1 if first < 128 else 2 if first < 224 else 3 if first < 240 else 4
    assert first < 128 or first >= 192
    assert len(encoded) == width
    assert all(128 <= byte < 192 for byte in encoded[1:])
    histogram[width] += 1
assert histogram == [0, 128, 1920, 61440, 1048576]
print("scalars by width", *histogram[1:])
