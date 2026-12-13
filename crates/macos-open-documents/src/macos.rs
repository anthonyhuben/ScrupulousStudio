use std::path::PathBuf;
use std::sync::{Arc, mpsc::Sender};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSObject, NSObjectProtocol};

const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const FILE_URL_DESCRIPTOR: u32 = u32::from_be_bytes(*b"furl");
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const OPEN_DOCUMENTS_EVENT: u32 = u32::from_be_bytes(*b"odoc");

struct HandlerIvars {
    sender: Sender<PathBuf>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements. This class is main-thread-only,
    // and it does not implement Drop, so Objective-C destruction cannot bypass Rust cleanup.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = HandlerIvars]
    struct FinderOpenHandler;

    // SAFETY: NSObjectProtocol adds no requirements beyond Objective-C object identity.
    unsafe impl NSObjectProtocol for FinderOpenHandler {}

    impl FinderOpenHandler {
        // SAFETY: This selector has the two NSAppleEventDescriptor arguments expected by
        // NSAppleEventManager and is invoked on the AppKit main thread.
        #[unsafe(method(handleOpenDocuments:reply:))]
        fn handle_open_documents(
            &self,
            event: &NSAppleEventDescriptor,
            _reply: &NSAppleEventDescriptor,
        ) {
            // SAFETY: The Apple Event Manager supplies a valid event descriptor. The
            // `paramDescriptorForKeyword:` selector returns an optional retained descriptor.
            let direct_object: Option<Retained<NSAppleEventDescriptor>> = unsafe {
                msg_send![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT]
            };
            let Some(direct_object) = direct_object else {
                return;
            };

            let item_count = direct_object.numberOfItems();
            if item_count <= 0 {
                self.enqueue_descriptor(&direct_object);
                return;
            }

            for index in 1..=item_count {
                if let Some(descriptor) = direct_object.descriptorAtIndex(index) {
                    self.enqueue_descriptor(&descriptor);
                }
            }
        }
    }
);

impl FinderOpenHandler {
    fn new_with_wake(
        mtm: MainThreadMarker,
        sender: Sender<PathBuf>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(HandlerIvars { sender, wake });
        // SAFETY: NSObject's `init` is the designated initializer for this class.
        unsafe { msg_send![super(this), init] }
    }

    fn enqueue_descriptor(&self, descriptor: &NSAppleEventDescriptor) {
        let file_url = descriptor.fileURLValue().or_else(|| {
            // SAFETY: `coerceToDescriptorType:` returns an optional retained descriptor;
            // the file URL type code is the standard Apple Event `furl` descriptor.
            let file_url_descriptor: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![descriptor, coerceToDescriptorType: FILE_URL_DESCRIPTOR] };
            file_url_descriptor?.fileURLValue()
        });
        let Some(path) = file_url.and_then(|url| url.path()) else {
            return;
        };
        if self
            .ivars()
            .sender
            .send(PathBuf::from(path.to_string()))
            .is_ok()
        {
            (self.ivars().wake)();
        }
    }
}

/// Keeps the Objective-C event target alive for the lifetime of the application.
pub struct OpenDocumentHandler {
    _handler: Retained<FinderOpenHandler>,
}

/// Registers the Finder `open documents` Apple Event and forwards file paths to `sender`.
pub fn install(
    sender: Sender<PathBuf>,
    wake: impl Fn() + Send + Sync + 'static,
) -> Result<OpenDocumentHandler, &'static str> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Err("Finder document events must be installed on the main thread.");
    };
    let handler = FinderOpenHandler::new_with_wake(mtm, sender, Arc::new(wake));
    let manager = NSAppleEventManager::sharedAppleEventManager();
    // SAFETY: The handler implements the registered selector with the expected Objective-C
    // signature and is retained in the returned guard for the full application lifetime.
    unsafe {
        let _: () = msg_send![
            &*manager,
            setEventHandler: &*handler,
            andSelector: sel!(handleOpenDocuments:reply:),
            forEventClass: CORE_EVENT_CLASS,
            andEventID: OPEN_DOCUMENTS_EVENT
        ];
    }
    Ok(OpenDocumentHandler { _handler: handler })
}
