// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The lock next to a transaction the user locked (#1518, D-1018), with
// what the lock means as its tooltip and its name for a screen reader.

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami

Kirigami.Icon {
    id: symbol

    // What the lock means, as the page words it.
    property string hint: ""

    implicitWidth: Kirigami.Units.iconSizes.small
    implicitHeight: Kirigami.Units.iconSizes.small
    source: "object-locked"
    Accessible.role: Accessible.Graphic
    Accessible.name: hint

    HoverHandler {
        id: hover
    }

    Controls.ToolTip.text: hint
    Controls.ToolTip.visible: hover.hovered && hint !== ""
    Controls.ToolTip.delay: Kirigami.Units.toolTipDelay
}
