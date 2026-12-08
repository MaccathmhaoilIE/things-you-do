use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
struct Count;
static BYTES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { BYTES.fetch_add(l.size(), Relaxed); unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static A: Count = Count;
fn main() {
    println!("Light {} bytes", std::mem::size_of::<ca72::light::Light>());
    let b0 = BYTES.load(Relaxed);
    let e = model_dee::engine::Engine::new();
    let b1 = BYTES.load(Relaxed);
    let v = ca72::light::Light::new(44100.0);
    let b2 = BYTES.load(Relaxed);
    let w = ca72::light::Light::with_filter(44100.0, 2, 23);
    let b3 = BYTES.load(Relaxed);
    let x = ca72::light::Light::with_filter(44100.0, 1, 23);
    let b4 = BYTES.load(Relaxed);
    println!("engine {} KiB, a FULL voice {} KiB, LITE {} KiB, ECO {} KiB", (b1-b0)/1024, (b2-b1)/1024, (b3-b2)/1024, (b4-b3)/1024);
    drop((e, v, w, x));
}
