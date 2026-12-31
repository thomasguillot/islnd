//! macOS's own notification center.

use std::{ptr::NonNull, sync::Mutex};

use block2::{DynBlock, RcBlock};
use islnd_core::log_error;
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSArray, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSettings, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use crate::notifications::Mac;

/// Called once, on any thread.
pub type Then = Box<dyn FnOnce(Mac) + Send>;
type Clicked = Box<dyn Fn(String) + Send + Sync>;

pub trait Center {
    fn status(&self, then: Then);
    fn ask(&self, then: Then);
    /// One with the same key takes the place of the one before.
    fn show(&self, key: &str, title: &str, host: Option<&str>, body: &str);
    fn remove(&self, key: &str);
    fn remove_all(&self);
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and Clicked may be called on any thread.
    #[unsafe(super(NSObject))]
    #[name = "IslndNotificationDelegate"]
    #[ivars = Clicked]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        // Without this, macOS shows none while the app is in front.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,
            ));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn clicked(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            (self.ivars())(response.notification().request().identifier().to_string());
            done.call(());
        }
    }
);

pub struct MacCenter {
    center: Retained<UNUserNotificationCenter>,
    // The center itself doesn't keep it alive.
    _delegate: Retained<Delegate>,
}

impl MacCenter {
    /// `clicked` gets the key of a notification, on any thread.
    pub fn new(clicked: impl Fn(String) + Send + Sync + 'static) -> Self {
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let delegate = Delegate::alloc().set_ivars(Box::new(clicked));
        // SAFETY: the plain init of NSObject.
        let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        Self {
            center,
            _delegate: delegate,
        }
    }
}

impl Center for MacCenter {
    fn status(&self, then: Then) {
        read_status(&self.center, then);
    }

    fn ask(&self, then: Then) {
        let then = Mutex::new(Some(then));
        let answered = RcBlock::new(move |_: Bool, error: *mut NSError| {
            // SAFETY: macOS passes a valid error or none.
            if let Some(error) = unsafe { error.as_ref() } {
                log_error("macOS allows no notifications", &error.code());
            }
            // A no can also mean that macOS never put up its question. The status tells.
            if let Some(then) = taken(&then) {
                read_status(&UNUserNotificationCenter::currentNotificationCenter(), then);
            }
        });
        let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Badge;
        self.center
            .requestAuthorizationWithOptions_completionHandler(options, &answered);
    }

    fn show(&self, key: &str, title: &str, host: Option<&str>, body: &str) {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        if let Some(host) = host {
            content.setSubtitle(&NSString::from_str(host));
        }
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(key),
            &content,
            None,
        );
        let added = RcBlock::new(|error: *mut NSError| {
            // SAFETY: macOS passes a valid error or none.
            if let Some(error) = unsafe { error.as_ref() } {
                log_error("can't show a notification", &error.code());
            }
        });
        self.center
            .addNotificationRequest_withCompletionHandler(&request, Some(&added));
    }

    fn remove(&self, key: &str) {
        let keys = NSArray::from_retained_slice(&[NSString::from_str(key)]);
        self.center
            .removeDeliveredNotificationsWithIdentifiers(&keys);
    }

    fn remove_all(&self) {
        self.center.removeAllDeliveredNotifications();
    }
}

fn read_status(center: &UNUserNotificationCenter, then: Then) {
    let then = Mutex::new(Some(then));
    let known = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        // SAFETY: macOS passes a valid object that lives until the block returns.
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        if let Some(then) = taken(&then) {
            then(match status {
                UNAuthorizationStatus::NotDetermined => Mac::NotAsked,
                UNAuthorizationStatus::Denied => Mac::Refused,
                _ => Mac::Allowed,
            });
        }
    });
    center.getNotificationSettingsWithCompletionHandler(&known);
}

fn taken(then: &Mutex<Option<Then>>) -> Option<Then> {
    then.lock().ok()?.take()
}
