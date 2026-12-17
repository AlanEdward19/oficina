//! O mínimo de COM para falar com o Shell e o áudio do Windows sem trazer
//! outra dependência: as interfaces que o `windows-sys` não descreve são
//! chamadas pela posição do método na tabela delas.

use std::ffi::c_void;
use windows_sys::{
    Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
    core::GUID,
};

/// Um ponteiro de interface que se solta sozinho.
pub struct Com(*mut c_void);

impl Com {
    /// Fica dono do ponteiro devolvido por uma chamada COM.
    pub fn own(ptr: *mut c_void) -> Option<Com> {
        (!ptr.is_null()).then_some(Com(ptr))
    }

    pub fn create(class: GUID, iid: GUID) -> Option<Com> {
        let mut ptr = std::ptr::null_mut();
        // SAFETY: os GUIDs vivem durante a chamada e `ptr` recebe a interface pedida.
        let ok = unsafe { CoCreateInstance(&class, std::ptr::null_mut(), CLSCTX_ALL, &iid, &mut ptr) } >= 0;
        if ok { Com::own(ptr) } else { None }
    }

    pub fn raw(&self) -> *mut c_void {
        self.0
    }

    /// O método `i` da tabela.
    ///
    /// # Safety
    /// `F` tem de ser a assinatura exata do método, com o ponteiro da interface na frente.
    pub unsafe fn method<F: Copy>(&self, i: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        // SAFETY: todo objeto COM começa com um ponteiro para a tabela; a assinatura é de quem chama.
        unsafe {
            let table = *(self.0 as *const *const *const c_void);
            std::mem::transmute_copy(&*table.add(i))
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: Release é o terceiro método de toda interface.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
            release(self.0);
        }
    }
}

/// Texto devolvido pelo COM (que o libera depois de copiado).
pub fn take_text(p: *mut u16) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: a API garante o zero no fim, e a memória é do alocador do COM.
    unsafe {
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        CoTaskMemFree(p as _);
        s
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
