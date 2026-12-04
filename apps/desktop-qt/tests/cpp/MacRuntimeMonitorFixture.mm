#import <AppKit/AppKit.h>

void postMacWakeNotificationForTest() {
  NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
  [workspace.notificationCenter postNotificationName:NSWorkspaceDidWakeNotification
                                              object:workspace];
}
