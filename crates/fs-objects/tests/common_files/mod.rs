//! The contract of the file port.
//!
//! Pattern: Template Method – one list of steps, run against every kind of `FileStore`.

use fs_kernel_objects::v5::Error;
use fs_kernel_objects::v5::files::FileStore;
use fs_kernel_objects::v5::original::sha256_hex;
use fs_kernel_types::{BasicValue, MediaType, Reference};

pub async fn file_store_conforms(f: &dyn FileStore) {
    let media = MediaType("text/plain".into());
    let r = f.write(b"hello".to_vec(), &media).await.unwrap();
    assert_eq!(
        r.iri.canonical(),
        format!("urn:sha256:{}", sha256_hex(b"hello"))
    );
    assert_eq!(r.media_type, media);
    assert_eq!(f.read(&r).await.unwrap(), b"hello");
    assert_eq!(f.write(b"hello".to_vec(), &media).await.unwrap(), r);
    let empty = f.write(Vec::new(), &media).await.unwrap();
    assert_eq!(f.read(&empty).await.unwrap(), Vec::<u8>::new());
    let mut wrong = r.clone();
    wrong.sha256 = [0; 32];
    assert!(matches!(f.read(&wrong).await, Err(Error::Invalid(_))));
    for name in ["00".to_owned(), sha256_hex(b"never written")] {
        let mut absent = r.clone();
        absent.iri = Reference::parse(&format!("urn:sha256:{name}")).unwrap();
        assert!(matches!(f.read(&absent).await, Err(Error::Unavailable(_))));
    }
}
