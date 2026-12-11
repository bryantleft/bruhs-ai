use super::DeviceStore;
use bruhs_mobile_client::{vault::SecretStore, ClientResult, Failure, FailureKind};
use core_foundation::{base::TCFType, data::CFData, dictionary::CFDictionary, string::CFString};
use security_framework::passwords::{delete_generic_password, get_generic_password};
use security_framework_sys::{
    access_control::kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
    base::{errSecDuplicateItem, errSecItemNotFound},
    item::{kSecAttrAccount, kSecAttrService, kSecClass, kSecClassGenericPassword, kSecValueData},
    keychain_item::{SecItemAdd, SecItemUpdate},
};

// security-framework-sys exports the protection values but omits their item key.
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecAttrAccessible: core_foundation::string::CFStringRef;
}

const SERVICE: &str = "dev.bruhs.mobile.rust";
fn failed() -> Failure {
    Failure::new(
        FailureKind::Storage,
        "Secure device storage is unavailable. Unlock the device and retry.",
    )
}
impl SecretStore for DeviceStore {
    fn get(&self, key: &str) -> ClientResult<Option<Vec<u8>>> {
        match get_generic_password(SERVICE, key) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.code() == errSecItemNotFound => Ok(None),
            Err(_) => Err(failed()),
        }
    }
    fn set(&self, key: &str, value: &[u8]) -> ClientResult<()> {
        // SAFETY: Security.framework exports these immutable CFString constants for
        // the lifetime of the process. Dictionaries retain their typed CF values.
        let (class, generic, service, account, data, access, unlocked) = unsafe {
            (
                CFString::wrap_under_get_rule(kSecClass),
                CFString::wrap_under_get_rule(kSecClassGenericPassword),
                CFString::wrap_under_get_rule(kSecAttrService),
                CFString::wrap_under_get_rule(kSecAttrAccount),
                CFString::wrap_under_get_rule(kSecValueData),
                CFString::wrap_under_get_rule(kSecAttrAccessible),
                CFString::wrap_under_get_rule(kSecAttrAccessibleWhenUnlockedThisDeviceOnly),
            )
        };
        let mut attrs = vec![
            (class, generic.as_CFType()),
            (service, CFString::new(SERVICE).as_CFType()),
            (account, CFString::new(key).as_CFType()),
        ];
        let query = CFDictionary::from_CFType_pairs(&attrs);
        let bytes = (data, CFData::from_buffer(value).as_CFType());
        attrs.push(bytes.clone());
        attrs.push((access, unlocked.as_CFType()));
        let add = CFDictionary::from_CFType_pairs(&attrs);
        // SAFETY: add is a live dictionary of SecItem attributes. No result is requested.
        let mut status = unsafe { SecItemAdd(add.as_concrete_TypeRef(), std::ptr::null_mut()) };
        if status == errSecDuplicateItem {
            let update = CFDictionary::from_CFType_pairs(&[bytes]);
            // SAFETY: query uniquely identifies our item. Both dictionaries live through the call.
            status =
                unsafe { SecItemUpdate(query.as_concrete_TypeRef(), update.as_concrete_TypeRef()) };
        }
        if status == 0 {
            Ok(())
        } else {
            Err(failed())
        }
    }
    fn remove(&self, key: &str) -> ClientResult<()> {
        match delete_generic_password(SERVICE, key) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == errSecItemNotFound => Ok(()),
            Err(_) => Err(failed()),
        }
    }
}
