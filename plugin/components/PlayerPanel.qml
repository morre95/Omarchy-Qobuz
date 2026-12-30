import QtQuick
import qs.Commons

Item {
  id: root

  required property var bar
  required property var strings
  required property var service
  required property real maxHeight

  property bool browsing: service.library.browse
  readonly property bool expanded: service.library.available && browsing
  readonly property Item keyTarget: expanded ? browserLoader.item : compact
  implicitHeight: expanded ? Math.min(maxHeight, Style.space(662)) : compact.implicitHeight

  signal closeRequested()
  signal tabRequested(int direction)
  signal openPlayerRequested()

  Connections {
    target: root.service.library
    function onBrowseChanged() { root.browsing = root.service.library.browse }
  }

  onKeyTargetChanged: if (keyTarget) keyTarget.forceActiveFocus()

  MusicPanel {
    id: compact
    visible: !root.expanded
    anchors.fill: parent
    bar: root.bar
    strings: root.strings
    service: root.service
    maxHeight: root.maxHeight
    onLibraryRequested: root.browsing = true
    onCloseRequested: root.closeRequested()
    onTabRequested: direction => root.tabRequested(direction)
    onOpenPlayerRequested: root.openPlayerRequested()
  }

  Loader {
    id: browserLoader
    anchors.fill: parent
    active: root.service.library.available
    visible: root.expanded
    sourceComponent: LibraryPanel {
      bar: root.bar
      strings: root.strings
      service: root.service
      onMinimizeRequested: root.browsing = false
      onDismissRequested: root.closeRequested()
    }
  }
}
