use std::io::Write;

pub(super) fn report(error: &(dyn std::error::Error + 'static)) {
    if let Some(error) = error.downcast_ref::<crate::store::StoreOpenError>() {
        if error.is_admission_refusal() {
            let _ = writeln!(std::io::stderr().lock(), "devscout: {error}");
        }
    }
}
