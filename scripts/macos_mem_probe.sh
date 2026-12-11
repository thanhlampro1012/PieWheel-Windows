#!/bin/bash
# Đo "sàn" RAM (physical footprint) của các kiểu process macOS tối giản, độc lập với PieWheel.
# Dùng để quyết định kiến trúc nào có thể đạt < 6 MB khi nghỉ.
set -u
W="${1:-/tmp/pwprobe}"; rm -rf "$W"; mkdir -p "$W"; cd "$W" || exit 1

cat > cf.c <<'EOF'
#include <CoreFoundation/CoreFoundation.h>
int main(void){ CFRunLoopRun(); return 0; }
EOF
cat > carbon.c <<'EOF'
#include <Carbon/Carbon.h>
static OSStatus h(EventHandlerCallRef c, EventRef e, void *u){ return noErr; }
int main(void){
  EventTypeSpec s = {kEventClassKeyboard, kEventHotKeyPressed};
  InstallApplicationEventHandler(h, 1, &s, NULL, NULL);
  EventHotKeyRef r; EventHotKeyID id = {'PWhk', 1};
  RegisterEventHotKey(kVK_ANSI_Q, optionKey, id, GetApplicationEventTarget(), 0, &r);
  RunApplicationEventLoop(); return 0;
}
EOF
cat > nsapp.m <<'EOF'
#import <AppKit/AppKit.h>
int main(void){ @autoreleasepool { NSApplication *a = [NSApplication sharedApplication];
  [a setActivationPolicy:NSApplicationActivationPolicyAccessory]; } [NSApp run]; return 0; }
EOF
cat > status.m <<'EOF'
#import <AppKit/AppKit.h>
int main(void){ @autoreleasepool { NSApplication *a = [NSApplication sharedApplication];
  [a setActivationPolicy:NSApplicationActivationPolicyAccessory];
  NSStatusItem *i = [[NSStatusBar systemStatusBar] statusItemWithLength:-1]; [i retain];
  i.button.title = @"PW"; } [NSApp run]; return 0; }
EOF
clang -O2 cf.c -framework CoreFoundation -o cf
clang -O2 carbon.c -framework Carbon -o carbon
clang -O2 nsapp.m -framework AppKit -o nsapp
clang -O2 status.m -framework AppKit -o status

for p in cf carbon nsapp status; do
  "./$p" & PID=$!
  sleep 8
  FP=$(vmmap --summary "$PID" 2>/dev/null | awk '/Physical footprint:/ {print $3; exit}')
  echo "PROBE $p footprint=$FP"
  kill "$PID" 2>/dev/null; wait "$PID" 2>/dev/null
done
