extern "C" { fn pthread_set_qos_class_self_np(q: u32, r: i32) -> i32; fn qos_class_self() -> u32; }
fn main() { unsafe {
    println!("start: owner {:#x}", qos_class_self());
    println!("set -> {}", pthread_set_qos_class_self_np(0x21, 0));
    let h = std::thread::spawn(|| qos_class_self()).join().unwrap();
    println!("owner {:#x}, a thread it starts {:#x}", qos_class_self(), h);
} }
