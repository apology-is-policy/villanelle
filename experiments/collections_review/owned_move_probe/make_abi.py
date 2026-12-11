from pathlib import Path
src=Path('candidates.rs').read_text()
start=src.index('#[derive(Default)]\nstruct Count')
end=src.index('#[derive(Clone, Copy, Debug)]\nenum Pattern')
prefix='''// Rust models called on identical C-owned inputs by native_timing.c.
use std::{mem::{self,MaybeUninit},ptr,slice,ffi::c_void};
extern "C"{fn free(p:*mut c_void);fn realloc(p:*mut c_void,n:usize)->*mut c_void;}
#[repr(C)] pub struct OwnedId{data:*mut u8,len:u64,cap:u64}
impl Drop for OwnedId { fn drop(&mut self){unsafe{free(self.data.cast());}} }
#[repr(C)] pub struct Row{key:u8,id:OwnedId}
#[repr(C)] pub struct Vector{data:*mut Row,len:u64,cap:u64}
'''
suffix='''
#[no_mangle]
pub unsafe extern "C" fn rust_probe(kind:u32,input:*const Vector,extra:*const Row,mid:usize,out:*mut Vector)->i32 {
    use Kernel::*;
    let kernel=match kind {0=>ReverseSwap,1=>LinearShift,2=>Guarded,3=>RotateBuffer,4=>SwapMerge,5=>PlanSwap,6=>LinearSwap,7=>BinarySwap,8=>BinaryShift,9=>RustReverse,10=>RustSort,_=>std::process::abort()};
    let raw=&*input; let mut data=raw.data; let mut n=raw.len as usize; let mut cap=raw.cap;
    assert_eq!(mem::size_of::<Row>(),32); assert_eq!(raw.cap,raw.len);
    if matches!(kernel,LinearSwap|BinarySwap|LinearShift|BinaryShift) {
        data=realloc(data.cast(),(n+1)*mem::size_of::<Row>()).cast();
        if data.is_null(){std::process::abort();}
        data.add(n).write(extra.read());n+=1;cap=n as u64;
    }
    let mut work=scratch(n,kernel);
    kernel.run::<false>(slice::from_raw_parts_mut(data,n),mid,&mut work,&mut Count::default());
    out.write(Vector{data,len:n as u64,cap});0
}
'''
Path('model_abi.rs').write_text(prefix+src[start:end]+suffix)
