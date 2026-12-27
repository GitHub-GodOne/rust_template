#import <Foundation/Foundation.h>
#import <ApplicationServices/ApplicationServices.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <ImageIO/ImageIO.h>
#include <signal.h>
#include "window.h"

// Capture one on-screen window only. The completion block never references
// caller-owned pointers, even when the bounded wait times out.
int rb_frame(BrowserWindow *target, uint8_t *buffer, int capacity) {
    @autoreleasepool {
        if (@available(macOS 14.0, *)) {
            if (!CGPreflightScreenCaptureAccess() || !AXIsProcessTrusted()) return -1;
            const pid_t pid = (pid_t)target->pid;
            dispatch_semaphore_t ready = dispatch_semaphore_create(0);
            __block NSData *jpeg = nil;
            __block BrowserWindow result = {0};
            [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES
              completionHandler:^(SCShareableContent *content, NSError *error) {
                SCWindow *selected = nil;
                for (SCWindow *w in content.windows) {
                    if (w.owningApplication.processID == pid && w.windowLayer == 0 &&
                        w.frame.size.width >= 200 && w.frame.size.height >= 100 &&
                        w.frame.size.width <= 7680 && w.frame.size.height <= 4320) {
                        selected = w;
                        break;
                    }
                }
                if (!selected || error) { dispatch_semaphore_signal(ready); return; }
                SCContentFilter *filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:selected];
                SCStreamConfiguration *cfg = [SCStreamConfiguration new];
                cfg.width = (size_t)selected.frame.size.width;
                cfg.height = (size_t)selected.frame.size.height;
                cfg.showsCursor = NO;
                cfg.ignoreShadowsSingleWindow = YES;
                result = (BrowserWindow){(uint32_t)pid, selected.windowID, (int)cfg.width, (int)cfg.height};
                [SCScreenshotManager captureImageWithFilter:filter configuration:cfg
                    completionHandler:^(CGImageRef image, NSError *failure) {
                    if (image && !failure) {
                        NSMutableData *data = [NSMutableData data];
                        CGImageDestinationRef dest = CGImageDestinationCreateWithData(
                            (__bridge CFMutableDataRef)data, CFSTR("public.jpeg"), 1, NULL);
                        if (dest) {
                            CGImageDestinationAddImage(dest, image, NULL);
                            if (CGImageDestinationFinalize(dest)) jpeg = data;
                            CFRelease(dest);
                        }
                    }
                    dispatch_semaphore_signal(ready);
                }];
            }];
            if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 2*NSEC_PER_SEC))
                || !jpeg.length || jpeg.length > (NSUInteger)capacity) return 0;
            *target = result;
            memcpy(buffer, jpeg.bytes, jpeg.length);
            return (int)jpeg.length;
        }
        return -1;
    }
}

static bool keyEvent(pid_t pid, CGKeyCode code, bool down, CGEventFlags flags,
                     const uint16_t *text, int length) {
    CGEventRef event = CGEventCreateKeyboardEvent(NULL, code, down);
    if (!event) return false;
    CGEventSetFlags(event, flags);
    if (text) CGEventKeyboardSetUnicodeString(event, length, text);
    CGEventPostToPid(pid, event);
    CFRelease(event);
    return true;
}

static int keyCode(int vk) {
    static const int letters[26] = {0,11,8,2,14,3,5,4,34,38,40,37,46,45,31,35,12,15,1,17,32,9,13,7,16,6};
    if (vk >= 65 && vk <= 90) return letters[vk-65];
    switch (vk) {
        case 8:return 51; case 9:return 48; case 13:return 36; case 27:return 53;
        case 33:return 116; case 34:return 121; case 35:return 119; case 36:return 115;
        case 37:return 123; case 38:return 126; case 39:return 124; case 40:return 125;
        case 45:return 114; case 46:return 117; case 116:return 96;
        default:return -1;
    }
}

int rb_input(const BrowserWindow *target, const BrowserEvent *e, const uint16_t *text, int length) {
    @autoreleasepool {
        pid_t pid = (pid_t)target->pid;
        if (pid <= 0 || !AXIsProcessTrusted()) return 0;
        // Re-check ownership and origin on every event; never fall back to the active app.
        NSArray *info = CFBridgingRelease(CGWindowListCopyWindowInfo(
            kCGWindowListOptionIncludingWindow, (CGWindowID)target->window));
        NSDictionary *w = info.firstObject;
        CGRect rect;
        if ([w[(__bridge NSString *)kCGWindowOwnerPID] intValue] != pid ||
            !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)
                w[(__bridge NSString *)kCGWindowBounds], &rect)) return 0;
        CGEventFlags flags = ((e->flags&1)?kCGEventFlagMaskAlternate:0) |
            ((e->flags&6)?kCGEventFlagMaskCommand:0) | ((e->flags&8)?kCGEventFlagMaskShift:0);
        if (e->kind == CLOSE_BROWSER) return kill(pid, SIGTERM)==0;
        if (e->kind == TEXT || e->kind == ADDRESS) {
            if (e->kind == ADDRESS) {
                keyEvent(pid,37,true,kCGEventFlagMaskCommand,NULL,0);
                keyEvent(pid,37,false,kCGEventFlagMaskCommand,NULL,0);
            }
            for (int i=0; i<length;) {
                int n = MIN(16,length-i);
                if (n==16 && CFStringIsSurrogateHighCharacter(text[i+n-1])) n--;
                if (!keyEvent(pid,0,true,0,text+i,n) || !keyEvent(pid,0,false,0,text+i,n)) return 0;
                i+=n;
            }
            return e->kind != ADDRESS ||
                (keyEvent(pid,36,true,0,NULL,0) && keyEvent(pid,36,false,0,NULL,0));
        }
        if (e->kind==KEY_DOWN || e->kind==KEY_UP) {
            int code=keyCode(e->key);
            return code<0 || keyEvent(pid,code,e->kind==KEY_DOWN,flags,NULL,0);
        }
        CGPoint p = CGPointMake(rect.origin.x+e->x, rect.origin.y+e->y);
        CGEventRef event;
        if (e->kind == SCROLL) {
            event=CGEventCreateScrollWheelEvent(NULL,kCGScrollEventUnitPixel,2,-e->dy,-e->dx);
            if (event) CGEventSetLocation(event,p);
        } else {
            CGMouseButton button=e->key==2?kCGMouseButtonRight:e->key==1?kCGMouseButtonCenter:kCGMouseButtonLeft;
            CGEventType type;
            if (e->kind == MOVE) type=(e->buttons&1)?kCGEventLeftMouseDragged:kCGEventMouseMoved;
            else if (button==kCGMouseButtonRight) type=e->kind==PRESS?kCGEventRightMouseDown:kCGEventRightMouseUp;
            else if (button==kCGMouseButtonCenter) type=e->kind==PRESS?kCGEventOtherMouseDown:kCGEventOtherMouseUp;
            else type=e->kind==PRESS?kCGEventLeftMouseDown:kCGEventLeftMouseUp;
            event=CGEventCreateMouseEvent(NULL,type,p,button);
            if (event) CGEventSetIntegerValueField(event,kCGMouseEventClickState,e->clicks);
        }
        if (!event) return 0;
        CGEventSetFlags(event,flags);
        CGEventPostToPid(pid,event);
        CFRelease(event);
        return 1;
    }
}
