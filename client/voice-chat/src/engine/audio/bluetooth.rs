//! Bluetooth microphones. Opening the microphone of a Bluetooth headset or
//! speaker switches it from its music profile (A2DP) to the hands-free one
//! (HFP): its sound drops to a muffled mono and, on macOS, the system volume
//! jumps to zero. When the system default microphone is such a device, the
//! voice chat opens a wired one (the built-in microphone) instead.
//!
//! macOS asks CoreAudio how each device is connected; elsewhere the device
//! name is all there is to go on.

/// How a device is connected to the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    BuiltIn,
    Usb,
    /// PCI, FireWire, Thunderbolt, AVB or a wired iPhone.
    Wired,
    Bluetooth,
    /// Virtual, aggregate, AirPlay, or not known.
    Other,
}

impl Transport {
    /// Wired microphones first, `None` for those not to open instead.
    fn rank(self) -> Option<u8> {
        match self {
            Transport::BuiltIn => Some(0),
            Transport::Usb => Some(1),
            Transport::Wired => Some(2),
            Transport::Bluetooth | Transport::Other => None,
        }
    }
}

/// Which microphone to open when the settings ask for the system default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The default one: it is not Bluetooth.
    Default,
    /// The default one is Bluetooth: open this wired one instead.
    Instead(String),
    /// The default one is Bluetooth and there is no wired one.
    OnlyBluetooth,
}

/// The microphone to open when the system default is `default`.
pub fn choose(default: &str, inputs: &[(String, Transport)]) -> Choice {
    let bluetooth = inputs
        .iter()
        .any(|(name, t)| name == default && *t == Transport::Bluetooth);
    if !bluetooth {
        return Choice::Default;
    }
    inputs
        .iter()
        .filter_map(|(name, t)| t.rank().map(|rank| (rank, name)))
        .min_by_key(|(rank, _)| *rank)
        .map_or(Choice::OnlyBluetooth, |(_, name)| {
            Choice::Instead(name.clone())
        })
}

/// [`choose`] for the default microphone among these input device names.
pub fn choose_input(default: &str, names: &[String]) -> Choice {
    choose(default, &with_transports(names))
}

/// The names among these input devices that are Bluetooth.
pub fn bluetooth_names(names: &[String]) -> Vec<String> {
    with_transports(names)
        .into_iter()
        .filter(|(_, t)| *t == Transport::Bluetooth)
        .map(|(name, _)| name)
        .collect()
}

/// A guess from the name alone: Windows calls the microphone of a
/// Bluetooth headset "Hands-Free", Linux has "bluez" in it.
pub fn bluetooth_by_name(name: &str) -> bool {
    let name = name.to_lowercase();
    ["bluetooth", "bluez", "hands-free", "handsfree"]
        .iter()
        .any(|word| name.contains(word))
}

#[cfg(target_os = "macos")]
fn with_transports(names: &[String]) -> Vec<(String, Transport)> {
    let devices = coreaudio::devices();
    names
        .iter()
        .map(|name| {
            let transport = devices
                .iter()
                .find(|d| d.input && &d.name == name)
                .map(|d| d.transport)
                .unwrap_or(if bluetooth_by_name(name) {
                    Transport::Bluetooth
                } else {
                    Transport::Other
                });
            (name.clone(), transport)
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn with_transports(names: &[String]) -> Vec<(String, Transport)> {
    names
        .iter()
        .map(|name| {
            let transport = if bluetooth_by_name(name) {
                Transport::Bluetooth
            } else {
                Transport::Other
            };
            (name.clone(), transport)
        })
        .collect()
}

#[cfg(target_os = "macos")]
pub use coreaudio::{Device, devices};

#[cfg(target_os = "macos")]
mod coreaudio {
    use super::Transport;
    use std::ffi::{CStr, c_char, c_void};
    use std::ptr::null;

    #[derive(Clone, Debug)]
    pub struct Device {
        pub name: String,
        pub transport: Transport,
        /// CoreAudio's four letters for the transport.
        pub code: String,
        pub input: bool,
    }

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectGetPropertyDataSize(
            id: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> i32;
        fn AudioObjectGetPropertyData(
            id: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringGetCString(
            string: *const c_void,
            buffer: *mut c_char,
            size: isize,
            encoding: u32,
        ) -> u8;
        fn CFRelease(object: *const c_void);
    }

    const fn code(c: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*c)
    }

    const SYSTEM: u32 = 1;
    const GLOBAL: u32 = code(b"glob");
    const INPUT: u32 = code(b"inpt");
    const UTF8: u32 = 0x0800_0100;

    fn address(selector: &[u8; 4], scope: u32) -> Address {
        Address {
            selector: code(selector),
            scope,
            element: 0,
        }
    }

    fn size_of(id: u32, address: &Address) -> Option<u32> {
        let mut size = 0;
        let status = unsafe { AudioObjectGetPropertyDataSize(id, address, 0, null(), &mut size) };
        (status == 0).then_some(size)
    }

    fn get<T: Copy>(id: u32, address: &Address, value: T) -> Option<T> {
        let mut value = value;
        let mut size = std::mem::size_of::<T>() as u32;
        // SAFETY: CoreAudio writes at most `size` bytes.
        let status = unsafe {
            AudioObjectGetPropertyData(id, address, 0, null(), &mut size, (&raw mut value).cast())
        };
        (status == 0 && size as usize == std::mem::size_of::<T>()).then_some(value)
    }

    fn name(id: u32) -> Option<String> {
        let string: *const c_void = get(id, &address(b"lnam", GLOBAL), null())?;
        if string.is_null() {
            return None;
        }
        let mut buffer = [0 as c_char; 1024];
        // SAFETY: the CFString is ours to release; the buffer is as long as we say.
        unsafe {
            let ok = CFStringGetCString(string, buffer.as_mut_ptr(), buffer.len() as isize, UTF8);
            CFRelease(string);
            (ok != 0).then(|| {
                CStr::from_ptr(buffer.as_ptr())
                    .to_string_lossy()
                    .into_owned()
            })
        }
    }

    fn transport(value: u32) -> Transport {
        match &value.to_be_bytes() {
            b"bltn" => Transport::BuiltIn,
            b"usb " => Transport::Usb,
            b"blue" | b"blea" => Transport::Bluetooth,
            b"pci " | b"1394" | b"thun" | b"eavb" | b"avb " | b"ccwd" => Transport::Wired,
            _ => Transport::Other,
        }
    }

    /// Every audio device of the system, without opening any of them.
    pub fn devices() -> Vec<Device> {
        let list = address(b"dev#", GLOBAL);
        let Some(size) = size_of(SYSTEM, &list) else {
            return Vec::new();
        };
        let mut ids = vec![0u32; size as usize / 4];
        let mut size = (ids.len() * 4) as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(SYSTEM, &list, 0, null(), &mut size, ids.as_mut_ptr().cast())
        };
        if status != 0 {
            return Vec::new();
        }
        ids.truncate(size as usize / 4);
        ids.into_iter()
            .filter_map(|id| {
                let kind = get(id, &address(b"tran", GLOBAL), 0u32).unwrap_or(0);
                let input = size_of(id, &address(b"stm#", INPUT)).is_some_and(|s| s > 0);
                Some(Device {
                    name: name(id)?,
                    transport: transport(kind),
                    code: String::from_utf8_lossy(&kind.to_be_bytes()).into_owned(),
                    input,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(list: &[(&str, Transport)]) -> Vec<(String, Transport)> {
        list.iter().map(|(n, t)| (n.to_string(), *t)).collect()
    }

    #[test]
    fn a_bluetooth_default_gives_way_to_a_wired_microphone() {
        let list = inputs(&[
            ("MINIRIG 4", Transport::Bluetooth),
            ("Teams Audio", Transport::Other),
            ("USB Mic", Transport::Usb),
            ("Micro MacBook Air", Transport::BuiltIn),
        ]);
        assert_eq!(
            choose("MINIRIG 4", &list),
            Choice::Instead("Micro MacBook Air".into())
        );
        assert_eq!(choose("USB Mic", &list), Choice::Default);
        assert_eq!(choose("Unknown", &list), Choice::Default);
        let only = inputs(&[
            ("MINIRIG 4", Transport::Bluetooth),
            ("Teams Audio", Transport::Other),
        ]);
        assert_eq!(choose("MINIRIG 4", &only), Choice::OnlyBluetooth);
    }

    /// `cargo test list_inputs -- --ignored --nocapture`: how this Mac's
    /// microphones are connected, without opening any.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn list_inputs() {
        let names: Vec<String> = devices()
            .into_iter()
            .filter(|d| d.input)
            .map(|d| {
                println!("{:<30} {} {:?}", d.name, d.code, d.transport);
                d.name
            })
            .collect();
        for name in &names {
            println!("default {name}: {:?}", choose_input(name, &names));
        }
    }

    #[test]
    fn names_hint_at_bluetooth() {
        assert!(bluetooth_by_name("Headset (MINIRIG 4 Hands-Free AG Audio)"));
        assert!(bluetooth_by_name("bluez_input.AA_BB"));
        assert!(!bluetooth_by_name("Microphone (Realtek Audio)"));
    }
}
