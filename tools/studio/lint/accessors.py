"""Bounds-checked accessor decoding for the local glTF 2.0 audit."""
import math
import struct

FORMATS={5120:("b",1),5121:("B",1),5122:("h",2),5123:("H",2),5125:("I",4),5126:("f",4)}
DIMENSIONS={"SCALAR":1,"VEC2":2,"VEC3":3,"VEC4":4,"MAT2":4,"MAT3":9,"MAT4":16}


def index(items,i,label):
    if type(i) is not int or not 0<=i<len(items):
        raise ValueError(f"{label}: index {i!r} outside 0..{len(items)-1}")
    return items[i]


def natural(v,label):
    if type(v) is not int or v<0:
        raise ValueError(f"{label}: negative/non-integer offset or count")
    return v


class Decoder:
    def __init__(self,doc,data):
        self.doc=doc;self.data=data;self.cache={}

    def entry(self,i):
        return index(self.doc.get("accessors",[]),i,"accessor")

    def read_rows(self,view_i,offset,count,kind,components,*,stride_allowed=True):
        view=index(self.doc.get("bufferViews",[]),view_i,"bufferView")
        if view.get("buffer",0)!=0:
            raise ValueError("Nonembedded buffer")
        if "EXT_meshopt_compression" in view.get("extensions",{}):
            raise ValueError("Compressed bufferView: decode meshopt first")
        fmt,size=FORMATS[kind];packed=size*components
        stride=natural(view.get("byteStride",packed),"byteStride")
        if stride<packed or stride%size or (not stride_allowed and stride!=packed):
            raise ValueError("Invalid bufferView stride")
        start=natural(view.get("byteOffset",0),"view.byteOffset")
        length=natural(view.get("byteLength"),"view.byteLength")
        off=natural(offset,"accessor.byteOffset")
        needed=off+((count-1)*stride+packed if count else 0)
        if needed>length or start+length>len(self.data) or (start+off)%size:
            raise ValueError("Accessor reads beyond aligned bufferView")
        if count>25_000_000:raise ValueError("Accessor count outside audit safety limit")
        start+=off
        layout=struct.Struct("<"+fmt*components)
        if stride==packed:
            return list(layout.iter_unpack(memoryview(self.data)[start:start+count*packed]))
        return [layout.unpack_from(self.data,start+j*stride) for j in range(count)]

    def read(self,i):
        if i in self.cache:return self.cache[i]
        a=self.entry(i);kind=a.get("componentType");shape=a.get("type")
        if kind not in FORMATS or shape not in DIMENSIONS:
            raise ValueError("Unknown accessor componentType or type")
        if shape.startswith("MAT") and kind!=5126:
            raise ValueError("Padded integer matrices are outside this model audit")
        count=natural(a.get("count"),"accessor.count");components=DIMENSIONS[shape]
        if count==0:raise ValueError("Empty accessor")
        if count>25_000_000:raise ValueError("Accessor count outside audit safety limit")
        if "bufferView" in a:
            rows=self.read_rows(a["bufferView"],a.get("byteOffset",0),count,kind,components)
        else:
            if "sparse" not in a:
                # A zero-initialized, no-buffer accessor is legal in glTF.
                # Downstream semantics (e.g. zero normals or empty UVs) still fail.
                pass
            rows=[(0,)*components]*count
        if "sparse" in a:
            s=a["sparse"];n=natural(s["count"],"sparse.count")
            if n==0 or n>count:raise ValueError("Invalid sparse count")
            ids=s["indices"];v=s["values"];t=ids["componentType"]
            if t not in (5121,5123,5125):raise ValueError("Invalid sparse index type")
            points=[r[0] for r in self.read_rows(ids["bufferView"],ids.get("byteOffset",0),n,t,1,stride_allowed=False)]
            if any(j<0 or j>=count for j in points) or any(x>=y for x,y in zip(points,points[1:])):
                raise ValueError("Sparse indices unsorted, duplicated or out of bounds")
            values=self.read_rows(v["bufferView"],v.get("byteOffset",0),n,kind,components,stride_allowed=False)
            for j,row in zip(points,values):rows[j]=row
        if a.get("normalized"):
            if kind not in (5120,5121,5122,5123):raise ValueError("Illegal normalized accessor component type")
            div={5120:127.,5121:255.,5122:32767.,5123:65535.}[kind]
            rows=[tuple(max(-1.,x/div) for x in row) for row in rows]
        self.cache[i]=rows
        return rows