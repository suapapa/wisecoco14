#!/usr/bin/env bash
set -euo pipefail

OUT_DIR="${1:-docs/references/hardware_capture}"
mkdir -p "$OUT_DIR"

TS="$(date +%Y%m%d_%H%M%S)"
echo "Capturing Wisecoco 14\" hardware probe to $OUT_DIR (timestamp: $TS)..."

{
  echo "# Captured: $(date -Iseconds)"
  echo "# Host: $(sysctl -n hw.model) / macOS $(sw_vers -productVersion) ($(sw_vers -buildVersion))"
  echo ""
  system_profiler SPDisplaysDataType
} > "$OUT_DIR/displays.txt"

{
  echo "# Captured: $(date -Iseconds)"
  ioreg -p IOUSB -l -w 0 | grep -E "\+-o|USB Product Name|USB Vendor Name|idVendor|idProduct|bcdDevice|bcdUSB|kUSBSerialNumberString|locationID|USBSpeed|UsbLinkSpeed" || true
} > "$OUT_DIR/usb_tree.txt"

{
  echo "# Captured: $(date -Iseconds)"
  hidutil list | grep -v "AppleSMCKeysEndpoint" || true
} > "$OUT_DIR/hid_list.txt"

{
  echo "# Captured: $(date -Iseconds)"
  ioreg -l -w 0 -c AppleATCDPAltModePort | grep -E "DisplayHints|ConnectionMapping|ProductName|ProductID|EDID UUID|MaxTotalPixelRate|MaxActivePixelRate|MaxW|MaxH|MaxBpc" || true
} > "$OUT_DIR/dp_altmode.txt"

{
  echo "# Captured: $(date -Iseconds)"
  ioreg -r -c AppleUserHIDDevice -l -w 0 | grep -E "\+-o|VendorID|ProductID|Product|Manufacturer|SerialNumber|LocationID|PrimaryUsage|MaxInputReportSize|ReportDescriptor|DeviceOpenedByEventSystem" | head -n 120 || true
} > "$OUT_DIR/hid_digitizers.txt"

{
  echo "# Captured: $(date -Iseconds)"
  log show --last 10m --predicate 'eventMessage CONTAINS[c] "transaction error" OR eventMessage CONTAINS[c] "AppleT8122USBXHCI" OR eventMessage CONTAINS[c] "istaric"' --style compact 2>/dev/null | tail -n 80 || echo "(log show unavailable or empty)"
} > "$OUT_DIR/usb_kernel_log.txt"

echo "Done! Files written:"
ls -la "$OUT_DIR"
