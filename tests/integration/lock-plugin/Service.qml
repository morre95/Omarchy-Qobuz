import QtQuick
import qs.Commons

Item {
  id: root
  property bool locked: false
  property bool strandedLock: false

  ShellIpc {
    target: "test-lock"
    function set(value: string): void { root.locked = value === "true" }
  }
}
