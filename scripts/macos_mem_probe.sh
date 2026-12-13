#!/bin/bash
# Đo "sàn" RAM (physical footprint) của các kiểu process macOS tối giản, độc lập với PieWheel.
# Dùng để quyết định kiến trúc nào có thể đạt < 6 MB khi nghỉ.
set -eu
W="${1:-/tmp/pwprobe}"
mkdir -p "$W"
cd "$W"

cat > cf.c <<'EOF'
#include <CoreFoundation/CoreFoundation.h>
#include <unistd.h>
// Không có nguồn sự kiện, CFRunLoopRun có thể trả về trước khi vmmap chạy.
int main(void){ CFRunLoopGetCurrent(); pause(); return 0; }
EOF
cat > carbon.c <<'EOF'
#include <Carbon/Carbon.h>
#include <CoreFoundation/CoreFoundation.h>
#include <unistd.h>
static OSStatus h(EventHandlerCallRef c, EventRef e, void *u){ return noErr; }
int main(void){
  EventTypeSpec s = {kEventClassKeyboard, kEventHotKeyPressed};
  InstallApplicationEventHandler(h, 1, &s, NULL, NULL);
  EventHotKeyRef r; EventHotKeyID id = {'PWhk', 1};
  RegisterEventHotKey(kVK_ANSI_Q, optionKey, id, GetApplicationEventTarget(), 0, &r);
  // Trên macOS 64-bit, dùng vòng lặp Core Foundation như helper của PieWheel.
  CFRunLoopRun();
  pause(); // Giữ tiến trình cho vmmap nếu vòng lặp không có nguồn sự kiện.
  return 0;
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
clang -O2 carbon.c -framework Carbon -framework CoreFoundation -o carbon
clang -O2 nsapp.m -framework AppKit -o nsapp
clang -O2 status.m -framework AppKit -o status

failed=0
for p in cf carbon nsapp status; do
  "./$p" & PID=$!
  sleep 8
  # vmmap thỉnh thoảng chưa đọc được tiến trình ở lần đầu.
  FP=""
  for attempt in 1 2 3; do
    if summary=$(vmmap --summary "$PID" 2>/dev/null); then
      FP=$(awk '/Physical footprint:/ {print $3; exit}' <<< "$summary")
      if [[ -n "$FP" ]]; then break; fi
    fi
    if ! kill -0 "$PID" 2>/dev/null; then break; fi
    if [[ $attempt != 3 ]]; then sleep 1; fi
  done
  if [[ -n "$FP" ]]; then
    echo "PROBE $p footprint=$FP"
  else
    echo "::warning::PROBE $p missing physical footprint" >&2
    failed=1
  fi
  # Chỉ chấp nhận 143 khi chính script gửi SIGTERM để kết thúc phép đo.
  stopped=0
  if kill -TERM "$PID" 2>/dev/null; then stopped=1; fi
  if wait "$PID" 2>/dev/null; then status=0; else status=$?; fi
  case "$stopped:$status" in
    1:0|1:143) continue ;;
    *)
      echo "::warning::PROBE $p unexpected exit $status" >&2
      failed=1 ;;
  esac
done
exit "$failed"
