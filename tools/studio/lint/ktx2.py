"""Strict verifier for the E92 RGBA8 KTX2/Zstandard texture profile."""
import struct

MAGIC=b"\xabKTX 20\xbb\r\n\x1a\n"


def decode_ktx2(raw):
    if len(raw)<80 or raw[:12]!=MAGIC:raise ValueError("Invalid KTX2 signature/header")
    vk,typesize,w,h,depth,layers,faces,count,compression,dfdo,dfdl,kvdo,kvdl,sgdo,sgdl=struct.unpack_from("<13I2Q",raw,12)
    if not (vk in (37,43) and typesize==1 and 0<w<=16384 and 0<h<=16384 and w*h<=64_000_000 and depth==layers==0 and faces==1):
        raise ValueError(f"Unsupported KTX2 profile: vkFormat={vk}, {w}x{h}, depth={depth}, layers={layers}, faces={faces}")
    if not 1<=count<=max(w,h).bit_length() or compression not in (0,2):
        raise ValueError("Unsupported KTX2 mip count/supercompression")
    table_end=80+24*count
    if table_end>len(raw):raise ValueError("Truncated KTX2 level table")
    spans=[(0,table_end)]
    for off,size,section in [(dfdo,dfdl,"DFD"),(kvdo,kvdl,"KVD"),(sgdo,sgdl,"SGD")]:
        if size:
            if off<table_end or off+size>len(raw):raise ValueError(f"Invalid KTX2 {section} range")
            spans.append((off,off+size))
    if dfdl<4 or struct.unpack_from("<I",raw,dfdo)[0]!=dfdl:raise ValueError("Invalid KTX2 data format descriptor")
    if compression==2:
        try:
            from compression import zstd
        except ImportError as exc:
            raise ValueError("Python 3.14 compression.zstd required for the E92 texture profile") from exc
    for i in range(count):
        off,n,unpacked=struct.unpack_from("<3Q",raw,80+24*i)
        expected=4*max(1,w>>i)*max(1,h>>i)
        if off<table_end or n==0 or off+n>len(raw) or unpacked!=expected:
            raise ValueError(f"Corrupt KTX2 level {i}: byte range or RGBA8 size")
        spans.append((off,off+n))
        payload=raw[off:off+n]
        if compression==2:
            try:
                # Read at most expected+1 decoded bytes; reject over-inflation.
                import io
                with zstd.ZstdFile(io.BytesIO(payload),"rb") as f:
                    pixels=f.read(expected+1)
            except Exception as exc:
                raise ValueError(f"Invalid KTX2 Zstandard payload in mip {i}") from exc
        else:pixels=payload
        if len(pixels)!=expected:raise ValueError(f"Incorrect decoded KTX2 pixel count in mip {i}")
    ranges=sorted(spans)
    if any(b>c for (_,b),(c,_) in zip(ranges,ranges[1:])):raise ValueError("Overlapping KTX2 sections")
    return "KTX2"