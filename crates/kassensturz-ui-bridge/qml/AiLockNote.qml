// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// What a lock on a transaction means while AI is on (#1518, D-1018): Rules
// and the AI leave it alone. In a file of its own so the list and the
// transaction page hold no AI text: while AI is off, they name only Rules
// (D-013).

import QtQuick
import org.kde.ki18n
import io.github.vondor.kassensturz

Item {
    id: note

    required property AiSwitch ai

    visible: ai.enabled

    readonly property KI18nContext i18nContext: KI18nContext {
        translationDomain: "kassensturz"
    }

    // `plain` while AI is off; the same with the AI named while it is on.
    function meaning(plain: string): string {
        if (!note.ai.enabled)
            return plain;
        return i18nContext.i18nc("@info what locking a transaction does", "Rules and the AI leave this transaction as it is. You can still change it yourself.");
    }
}
