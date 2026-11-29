// SPDX-FileCopyrightText: 2026 KassenSturz contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The AI provider and the user's consent (M5.7, D-202 to D-205): where the
// AI runs (address and model), how its key is kept, a test of the
// connection, and the plain statement of what KassenSturz sends to a
// provider on another computer, which the user agrees to or takes back.
// Last, whether the user's own AI tools may prepare changes, which the user
// confirms in the chat sidebar (M5.10, D-219). Everything here is kept for
// this computer, never in a book (D-168). The page is hidden with the rest
// of AI while the switch is off (D-013).

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs as Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.ki18n
import io.github.vondor.kassensturz

Kirigami.ScrollablePage {
    id: page

    required property AiSwitch ai
    required property AiSettings settings

    readonly property KI18nContext i18nContext: KI18nContext {
        translationDomain: "kassensturz"
    }

    // What settings.load() found: the saved provider and consent.
    property var form: ({})
    // What the last save, key removal or test answered.
    property var saveResult: ({})
    property var keyResult: ({})
    property var testResult: ({})
    // The notes for the AI are folded away until the user opens them, so
    // their text box isn't taken for the chat (B-393, D-868).
    property bool notesShown: false
    // The hint under the address: where it points, or why it can't be used.
    property var addressCheck: ({})
    // The same check as if plain http:// were allowed: where the typed
    // address is, even while its http:// is still refused, so the one
    // setup screen can say so before the user agrees (B-391, D-866).
    property var openCheck: ({})
    // Whether something was saved just now, for the note under the buttons.
    property bool justSaved: false
    // Whether the settings file couldn't be written.
    property bool notWritten: false
    // Whether the kept key was removed just now.
    property bool keyRemoved: false
    // Whether a refused save turned the saved opt-in to plain http:// off
    // (R2-4): the box shows what is in force, and a note says it changed.
    property bool unencryptedOff: false
    // The example request of the consent dialog.
    property var sample: ({})

    // What the model can do: from the test that just ran, else the result
    // kept from the last test of this address and model (D-294). Empty while
    // the form differs from what is saved, since it is about the saved model.
    readonly property var abilities: providerChanged ? ({})
        : (testResult.models !== undefined ? testResult : (form.capability ?? ({})))

    // Whether the provider part of the form differs from what is saved.
    readonly property bool providerChanged: addressField.text.trim() !== (form.address ?? "")
        || modelField.text.trim() !== (form.model ?? "")
        || keyUseBox.currentValue !== (form.keyUse ?? "none")
        || allowUnencrypted !== (form.allowUnencrypted === true)
    // Whether the user allows plain http:// to another computer (D-746):
    // the box, counted only for an http:// address.
    readonly property bool allowUnencrypted: allowUnencryptedBox.checked
        && /^http:\/\//i.test(addressField.text.trim())
    // Whether a provider is saved that can be used.
    readonly property bool hasProvider: (form.address ?? "") !== "" && (form.model ?? "") !== ""
        && (form.addressError ?? "") === ""
    // Whether a server is saved, even if no model is chosen yet: enough to
    // ask which models it offers.
    readonly property bool hasServer: (form.address ?? "") !== "" && (form.addressError ?? "") === ""
    // Whether the connection is tested right after the next save, so that
    // the user sees the models to choose from (or what is wrong).
    property bool testAfterSave: false
    // Whether the connection is tested again once the test that is running
    // ends, because the user agreed to sending while it ran (B-407).
    property bool testAfterConsent: false

    // The user just agreed to what is sent. A test that was refused for
    // want of that agreement, or that listed no models yet, runs again at
    // once with the saved key, so the models appear without "Test the
    // connection" (B-407).
    function afterConsent() {
        const refused = testResult.code === "ai.no-consent" || abilities.functions === "no-consent";
        if (!hasServer || !(refused || (form.model ?? "") === "")) {
            return;
        }
        if (settings.testing) {
            testAfterConsent = true;
            return;
        }
        testResult = ({});
        settings.testConnection("");
    }

    // The model is chosen from the provider's list as soon as a test has
    // listed it (B-396, D-871); "Enter another name…" or a provider without
    // a list leaves the plain text field. Only the name is saved, as before.
    readonly property var offeredModels: testResult.models ?? []
    property bool typingName: false
    // The model's name as it would be saved.
    readonly property string chosenModel: modelField.text
    readonly property bool modelListShown: offeredModels.length > 0 && !typingName
    // A provider that answered the test but named no models: the user types
    // the name, calmly, and saving works as before.
    readonly property bool noModelList: testResult.code !== undefined || (testResult.models !== undefined && testResult.models.length === 0)
    // Embedding models only turn text into numbers for searching; they can't
    // answer in the chat, so they are shown but can't be chosen.
    function searchOnly(name: string): bool {
        return /embed/i.test(name);
    }
    readonly property var modelChoices: offeredModels.map(name => ({ value: name, search: searchOnly(name) }))
        .concat([{ value: "", search: false }])

    // Reads what is saved into the page and the fields.
    function reload() {
        form = settings.load();
        addressField.text = form.address ?? "";
        modelField.text = form.model ?? "";
        keyUseBox.currentIndex = Math.max(0, keyUseBox.indexOfValue(form.keyUse ?? "none"));
        allowUnencryptedBox.checked = form.allowUnencrypted === true;
        runCheck(form.address ?? "");
    }

    // An address typed without its scheme, such as `localhost:1234/v1`,
    // gets `http://` in front, in the field, so the user sees what is
    // checked and saved (B-387, D-860).
    function completeAddress() {
        const completed = settings.withScheme(addressField.text);
        if (completed !== addressField.text.trim()) {
            addressField.text = completed;
        }
    }

    // The user chose "Allow unencrypted connections" in the message that
    // refused a plain http:// address (B-387, D-860): the box is ticked,
    // which shows its warning, and nothing is saved until the user saves.
    function allowUnencryptedNow() {
        allowUnencryptedBox.checked = true;
        saveResult = ({});
        testResult = ({});
        checkAddress();
        allowUnencryptedBox.forceActiveFocus();
    }

    // Checks the address as typed, with the "Allow unencrypted
    // connections" box as it is now.
    function checkAddress() {
        completeAddress();
        runCheck(addressField.text);
    }

    // Checks the address while it is typed, without changing the text in
    // the field, so the user sees at once whether it can be used (B-392,
    // D-867).
    function checkTyped() {
        const typed = settings.withScheme(addressField.text);
        runCheck(typed);
    }

    // Checks `address` as the box allows it, and as if http:// were allowed.
    function runCheck(address: string) {
        const empty = address.trim() === "";
        addressCheck = empty ? ({}) : settings.check(address, allowUnencryptedBox.checked);
        openCheck = empty ? ({}) : settings.check(address, true);
    }

    // The typed address is on another computer.
    readonly property bool remote: openCheck.place === "other"
    // ... and its connection would not be encrypted.
    readonly property bool plainHttp: remote && openCheck.unencrypted === true
    // One screen and one agreement for a provider on another computer
    // (B-391, D-866): what leaves the computer, the warning for http://
    // only when it applies, and one box for both. Shown until the saved
    // provider is the typed one and the user has agreed to it; reading it
    // again stays under "What is sent", and each question still shows
    // what it sends.
    // The agreement belongs to the address, so choosing a model after the
    // first "Save and test" keeps it: only another address, or no agreement
    // yet, shows the screen again (B-408).
    readonly property bool oneScreen: remote && !settings.fake
        && (addressField.text.trim() !== (form.address ?? "") || form.consent !== "given")

    // Whether the address as typed is one no server can have.
    readonly property bool addressWrong: addressCheck.code === "ai.bad-address"

    function save() {
        justSaved = false;
        notWritten = false;
        keyRemoved = false;
        unencryptedOff = false;
        keyResult = ({});
        testResult = ({});
        completeAddress();
        // Agreed on the one setup screen: saved, then agreed, then tested.
        const shownAsOne = oneScreen;
        const agreeing = shownAsOne && agreeBox.checked;
        // A new address is asked for its models at once (B-396, D-871).
        const addressChanged = addressField.text.trim() !== (form.address ?? "");
        const result = settings.save(addressField.text, modelField.text, keyUseBox.currentValue, keyField.text, allowUnencrypted);
        if (result.saved === true) {
            // Without a model there is nothing to ask yet, so the test that
            // lists the models follows at once, with the key still typed.
            if (agreeing) {
                notWritten = !settings.giveConsent();
            }
            const test = testAfterSave || modelField.text.trim() === "" || addressChanged || agreeing;
            if (test) {
                settings.testConnection(keyField.text);
            }
            keyField.text = "";
            keyField.hide();
            saveResult = ({});
            keyResult = (result.keyError ?? "") !== "" ? ({ code: result.keyError }) : ({});
            justSaved = true;
            reload();
            agreeBox.checked = false;
            // The one screen already showed what is sent; the dialog is
            // only for a save that didn't show it.
            if (result.consentNeeded === true && !shownAsOne) {
                consentDialog.show();
            }
            if (test) {
                justSaved = false;
            }
            testAfterSave = false;
        } else if (result.code !== undefined) {
            saveResult = result;
            if (result.unencryptedOff === true) {
                // Only the box was saved: read what is in force, but keep
                // what the user typed in the fields.
                form = settings.load();
                unencryptedOff = true;
            }
        } else {
            saveResult = ({});
            notWritten = true;
        }
    }

    // The provider answers when `/v1` ends the address: save that address
    // and test it.
    function useV1() {
        addressField.text = addressField.text.trim().replace(/\/+$/, "") + "/v1";
        checkAddress();
        testAfterSave = true;
        save();
    }

    function removeKey() {
        keyResult = settings.forgetKey();
        justSaved = false;
        if (keyResult.ok === true) {
            keyResult = ({});
            keyRemoved = true;
        }
    }

    title: i18nContext.i18nc("@title", "AI provider and privacy")
    visible: ai.enabled
    Component.onCompleted: reload()

    Connections {
        target: page.settings

        function onTestFinished(result: var) {
            page.testResult = result;
            page.typingName = false;
            if (page.testAfterConsent) {
                page.testAfterConsent = false;
                page.afterConsent();
            }
            // With no name chosen yet, the first model that can chat is
            // shown as the choice; it is used once the user saves.
            if (modelField.text.trim() === "") {
                const first = page.offeredModels.find(name => !page.searchOnly(name));
                if (first !== undefined) {
                    modelField.text = first;
                }
            }
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Information
            visible: page.settings.fake
            text: page.i18nContext.i18nc("@info", "Test mode: this copy of KassenSturz answers as a made-up model built into it. Nothing you do on this page, or ask later, is sent anywhere.")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: page.i18nContext.i18nc("@info", "Choose the AI that answers your questions. It can run on this computer, for example with Ollama or LM Studio, or at a company that offers the OpenAI-compatible interface. These settings are kept on this computer only, never in your book.")
        }

        Kirigami.FormLayout {
            Layout.fillWidth: true

            // The kind of service (D-928): OpenAI-compatible, or an AI
            // provider plugin that translates for another interface. Shown
            // only once such a plugin was added, or one is chosen; kept as
            // soon as it is chosen. A plugin's name is its own text.
            Controls.ComboBox {
                id: serviceKindBox

                readonly property var kinds: page.settings.serviceKinds()

                // Shows the saved choice. Set rather than bound: the box
                // sets its index itself on phones, which would end a binding.
                function showChoice() {
                    currentIndex = Math.max(0, indexOfValue(page.settings.serviceKind()));
                }

                Kirigami.FormData.label: page.i18nContext.i18nc("@label:listbox", "Kind of service:")
                visible: kinds.length > 0 || page.settings.serviceKind() !== ""
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                textRole: "text"
                valueRole: "value"
                model: [{ value: "", text: page.i18nContext.i18nc("@item:inlistbox a kind of AI service", "OpenAI-compatible (most services and local servers)") }]
                    .concat(kinds.map(item => ({ value: item.id, text: Plain.plain(item.name) })))
                Component.onCompleted: showChoice()
                onActivated: {
                    ActionLog.taken("AiSettingsPage_serviceKind")
                    page.notWritten = !page.settings.setServiceKind(currentValue);
                    showChoice();
                }
            }

            Controls.Label {
                visible: serviceKindBox.visible
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                text: page.i18nContext.i18nc("@info", "A plugin only translates for a service with another interface. KassenSturz still sends everything itself, only to the address below, shows you first what is sent, and keeps your key away from the plugin.")
            }

            Controls.TextField {
                id: addressField
                objectName: "addressField"
                Kirigami.FormData.label: page.i18nContext.i18nc("@label:textbox", "Address:")
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                inputMethodHints: Qt.ImhUrlCharactersOnly | Qt.ImhNoPredictiveText
                onEditingFinished: page.checkAddress()
                onTextEdited: typingCheck.restart()
                onAccepted: {
                    ActionLog.taken("AiSettingsPage_forceActiveFocus")
                    modelField.forceActiveFocus()
                }
            }

            // The example sits next to the field, never in it, so nobody takes
            // it for part of their own address (B-392, D-867).
            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                color: Kirigami.Theme.disabledTextColor
                text: page.i18nContext.i18nc("@info %1 is an example web address", "For example: %1", "https://ai.example.test/v1")
            }

            Timer {
                id: typingCheck
                interval: 400
                onTriggered: page.checkTyped()
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                visible: page.addressCheck.place !== undefined && page.addressCheck.unencrypted !== true
                type: Kirigami.MessageType.Positive
                text: page.i18nContext.i18nc("@info", "The address looks right.")
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                visible: page.addressWrong
                type: Kirigami.MessageType.Error
                text: page.i18nContext.i18nc("@info", "This isn't an address KassenSturz can use. It must start with https:// or http://, then the server's name, without spaces, for example https://ai.example.test/v1. Saving waits until the address is right.")
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                visible: page.addressCheck.place !== undefined
                text: page.addressCheck.place === "this"
                    ? page.i18nContext.i18nc("@info", "This address is on this computer. What you ask never leaves it.")
                    : page.i18nContext.i18nc("@info", "This address is on another computer, even if it is at home. Before anything is sent, you read what is sent and agree.")
            }

            // Plain http:// to another computer only when the user ticks it
            // (D-746). Shown only for such an address, so nobody who uses
            // https:// or this computer has to think about it.
            Controls.CheckBox {
                id: allowUnencryptedBox
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                visible: !page.oneScreen && (page.addressCheck.code === "ai.plain-http" || page.addressCheck.unencrypted === true)
                text: page.i18nContext.i18nc("@option:check", "Allow unencrypted connections")
                onToggled: {
                    ActionLog.taken("AiSettingsPage_allowUnencrypted")
                    page.checkAddress()
                }
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                visible: !page.oneScreen && page.addressCheck.unencrypted === true
                type: page.addressCheck.network === "home" ? Kirigami.MessageType.Warning : Kirigami.MessageType.Error
                text: page.addressCheck.network === "home"
                    ? page.i18nContext.i18nc("@info", "This connection is not secure: it isn't encrypted. Anyone on the same network, for example on your Wi-Fi, could read what is sent, the provider's key included. Use it only in a home network you trust. An https:// address is safer.")
                    : page.i18nContext.i18nc("@info", "Warning: this address may be on the Internet, and the connection isn't encrypted. Anyone on the way could read and change what is sent: your questions, information from your book and the provider's key. Use the provider's https:// address instead, unless you know exactly what you are doing.")
            }

            Controls.ComboBox {
                id: modelBox
                Kirigami.FormData.label: page.i18nContext.i18nc("@label:textbox", "Model:")
                visible: page.modelListShown
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                model: page.modelChoices
                valueRole: "value"
                displayText: modelField.text !== "" ? modelField.text : page.i18nContext.i18nc("@item:inlistbox", "Choose a model…")
                delegate: Controls.ItemDelegate {
                    required property var modelData
                    width: ListView.view ? ListView.view.width : implicitWidth
                    enabled: !modelData.search
                    // A model's name is the provider's text, shown as it is.
                    text: Plain.plain(modelData.value === ""
                        ? page.i18nContext.i18nc("@item:inlistbox", "Enter another name…")
                        : (modelData.search
                            ? page.i18nContext.i18nc("@item:inlistbox %1 is a model's name", "%1 (only for searching, not for the chat)", modelData.value)
                            : modelData.value))
                }
                onActivated: index => {
                    ActionLog.taken("AiSettingsPage_activated")
                    const chosen = page.modelChoices[index];
                    if (chosen.value === "") {
                        page.typingName = true;
                        modelField.forceActiveFocus();
                    } else if (!chosen.search) {
                        modelField.text = chosen.value;
                    }
                }
            }

            Controls.TextField {
                id: modelField
                Kirigami.FormData.label: page.i18nContext.i18nc("@label:textbox", "Model:")
                visible: !page.modelListShown
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                placeholderText: page.i18nContext.i18nc("@info:placeholder the name of an AI model", "The model's name, as the provider calls it")
                inputMethodHints: Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                visible: !page.modelListShown && page.noModelList && page.offeredModels.length === 0
                text: page.i18nContext.i18nc("@info", "This provider doesn't name its models. Please type the name.")
            }

            Controls.Button {
                visible: page.typingName && page.offeredModels.length > 0
                flat: true
                icon.name: "view-list-details"
                text: page.i18nContext.i18nc("@action:button", "Choose from the provider's list")
                onClicked: {
                    ActionLog.taken("AiSettingsPage_backToList")
                    page.typingName = false
                }
            }

            Controls.ComboBox {
                id: keyUseBox
                Kirigami.FormData.label: page.i18nContext.i18nc("@label:listbox", "The provider's key:")
                textRole: "text"
                valueRole: "value"
                model: [
                    { value: "none", text: page.i18nContext.i18nc("@item:inlistbox how the provider's key is kept", "The provider needs no key") },
                    { value: "ask", text: page.i18nContext.i18nc("@item:inlistbox how the provider's key is kept", "I type it each time") },
                    { value: "remember", text: page.i18nContext.i18nc("@item:inlistbox how the provider's key is kept", "Keep it until I close KassenSturz") },
                    { value: "save", text: page.i18nContext.i18nc("@item:inlistbox how the provider's key is kept", "Save it with my other saved secrets") },
                ]
            }

            SecretField {
                id: keyField
                Kirigami.FormData.label: keyUseBox.currentValue === "ask"
                    ? page.i18nContext.i18nc("@label:textbox", "Key for the test:")
                    : page.i18nContext.i18nc("@label:textbox", "Key:")
                visible: keyUseBox.currentValue !== "none"
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                placeholderText: page.i18nContext.i18nc("@info:placeholder", "Paste the key here")
                onAccepted: {
                    ActionLog.taken("AiSettingsPage_save")
                    page.save()
                }
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                visible: keyUseBox.currentValue !== "none"
                text: {
                    switch (keyUseBox.currentValue) {
                    case "ask":
                        return page.i18nContext.i18nc("@info", "KassenSturz asks for the key whenever the AI needs it and forgets it at once. The key you type here is used for the test only.");
                    case "remember":
                        return page.i18nContext.i18nc("@info", "KassenSturz keeps the key in memory only, never in a file, and forgets it when you close it. The key is never shown again, here or anywhere.");
                    default:
                        return page.i18nContext.i18nc("@info", "KassenSturz saves the key where it saves bank PINs (see Password storage in Settings), never in your book or in a file of its own. The key is never shown again, here or anywhere. Leave the field empty to keep the saved key.");
                    }
                }
            }

            // The one setup screen for a provider on another computer
            // (B-391, D-866).
            ColumnLayout {
                id: oneScreenBlock
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                visible: page.oneScreen
                spacing: Kirigami.Units.largeSpacing

                Kirigami.Heading {
                    level: 3
                    text: page.i18nContext.i18nc("@title:group", "What leaves this computer")
                }

                // B-470: a consent in the file whose seal couldn't be
                // confirmed used to explain itself only in the `!oneScreen`
                // section below, which is hidden while consent is missing.
                Kirigami.InlineMessage {
                    objectName: "consentUnconfirmedNotice"
                    Layout.fillWidth: true
                    type: Kirigami.MessageType.Warning
                    visible: (page.form.consentUnconfirmedDay ?? "") !== ""
                        && addressField.text.trim() === (page.form.address ?? "")
                    text: !visible ? "" : page.form.consentKeychainUnreadable
                        ? Plain.plain(page.i18nContext.i18nc("@info %1 is a date", "You agreed on %1, but KassenSturz can't read your password storage right now, so it can't confirm that agreement. Make sure the password storage (for example KWallet) is running and unlocked, then restart KassenSturz. Nothing is sent to this provider until the agreement can be confirmed or you agree again.", page.form.consentUnconfirmedDay))
                        : Plain.plain(page.i18nContext.i18nc("@info %1 is a date", "You agreed on %1, but KassenSturz can't confirm that agreement any more: it was kept only until KassenSturz closed, or it wasn't given in KassenSturz. Nothing is sent to this provider until you read what is sent and agree again.", page.form.consentUnconfirmedDay))
                }

                AiConsentStatement {
                    Layout.fillWidth: true
                    ai: page.ai
                    settings: page.settings
                    // The address as typed; the warning for http:// follows
                    // once, below.
                    form: ({ address: addressField.text.trim(), unencrypted: false })
                }

                Controls.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: page.i18nContext.i18nc("@info", "Before each question goes, you see exactly what it sends and can leave words out.")
                }

                Kirigami.InlineMessage {
                    Layout.fillWidth: true
                    visible: page.plainHttp
                    type: page.openCheck.network === "home" ? Kirigami.MessageType.Warning : Kirigami.MessageType.Error
                    text: page.openCheck.network === "home"
                        ? page.i18nContext.i18nc("@info", "This connection is not secure: it isn't encrypted. Anyone on the same network, for example on your Wi-Fi, could read what is sent, the provider's key included. Use it only in a home network you trust. An https:// address is safer.")
                        : page.i18nContext.i18nc("@info", "Warning: this address may be on the Internet, and the connection isn't encrypted. Anyone on the way could read and change what is sent: your questions, information from your book and the provider's key. Use the provider's https:// address instead, unless you know exactly what you are doing.")
                }

                Controls.CheckBox {
                    id: agreeBox
                    objectName: "agreeBox"
                    Layout.fillWidth: true
                    text: Plain.plain(page.plainHttp
                        ? page.i18nContext.i18nc("@option:check", "I have read this and agree, also to the unencrypted connection.")
                        : page.i18nContext.i18nc("@option:check", "I have read this and agree."))
                    onToggled: {
                        ActionLog.taken("AiSettingsPage_agreeOnOneScreen")
                        if (page.plainHttp) {
                            allowUnencryptedBox.checked = checked;
                            page.checkAddress();
                        }
                    }
                }

                Controls.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    font: Kirigami.Theme.smallFont
                    visible: !agreeBox.checked
                    text: page.plainHttp
                        ? page.i18nContext.i18nc("@info", "Saving waits until you agree, because the connection isn't encrypted.")
                        : page.i18nContext.i18nc("@info", "This provider is on another computer. Nothing is sent to it until you have read what KassenSturz sends and agreed.")
                }
            }

            RowLayout {
                spacing: Kirigami.Units.largeSpacing

                Controls.Button {
                    objectName: "saveButton"
                    text: Plain.plain(page.oneScreen && agreeBox.checked
                        ? page.i18nContext.i18nc("@action:button", "Save and test")
                        : page.i18nContext.i18nc("@action:button", "Save"))
                    icon.name: "document-save"
                    enabled: addressField.text.trim() !== "" && !page.addressWrong
                        && (page.providerChanged || keyField.text !== "" || (page.oneScreen && agreeBox.checked))
                        && !(page.plainHttp && page.oneScreen && !agreeBox.checked)
                    onClicked: {
                        ActionLog.taken("AiSettingsPage_save_2")
                        page.save()
                    }
                }

                Controls.Button {
                    text: page.i18nContext.i18nc("@action:button", "Test connection")
                    icon.name: "network-connect"
                    enabled: page.hasServer && !page.providerChanged && !page.settings.testing
                    onClicked: {
                        ActionLog.taken("AiSettingsPage_testConnection")
                        page.testResult = ({});
                        page.justSaved = false;
                        page.keyRemoved = false;
                        page.unencryptedOff = false;
                        page.settings.testConnection(keyField.text);
                    }
                }

                Controls.BusyIndicator {
                    running: page.settings.testing
                    visible: running
                }
            }

            // An agreement whose seal couldn't be saved holds only until
            // KassenSturz closes (B-259, B-324, B-470): shown right below
            // Save / Test connection so the user learns it now instead of
            // below the fold or after the next start.
            Kirigami.InlineMessage {
                objectName: "consentUntilCloseWarning"
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                visible: page.hasServer && page.form.consent === "given" && page.form.consentUntilClose === true
                type: Kirigami.MessageType.Warning
                text: page.i18nContext.i18nc("@info", "This agreement holds only until KassenSturz closes: it couldn't be kept where KassenSturz saves PINs and keys. To keep it, choose a place under Settings → Advanced → Password storage, check that it is unlocked, and agree again.")
            }

            Controls.Button {
                visible: page.settings.fake
                text: page.i18nContext.i18nc("@action:button", "Use the built-in test model")
                icon.name: "tools-wizard"
                onClicked: {
                    ActionLog.taken("AiSettingsPage_useBuiltTest")
                    addressField.text = page.form.testAddress ?? "";
                    modelField.text = page.form.testModel ?? "";
                    keyUseBox.currentIndex = keyUseBox.indexOfValue("none");
                    page.checkAddress();
                }
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                visible: page.hasServer
                text: page.i18nContext.i18nc("@info", "The test asks the provider for its list of models. When a model is chosen, it also sends one short test question with a made-up test function, to see whether the model can call functions. Nothing from your books is sent. A provider on another computer only gets the test question after you agreed under “What is sent”.")
            }

            Controls.Button {
                id: testRequestToggle
                objectName: "testRequestToggle"
                visible: page.hasProvider
                flat: true
                checkable: true
                text: Plain.plain(checked ? page.i18nContext.i18nc("@action:button", "Hide what the test sends") : page.i18nContext.i18nc("@action:button", "Show what the test sends"))
            }

            // `fillWidth` is needed: with only a maximum, the box took the
            // width of one character, and the request ran down the page one
            // letter per line over what lay below it (B-431). No fixed
            // height either: a text area doesn't clip, so a request taller
            // than a fixed height was drawn over the banners and the "What
            // is sent" section below it. Its own height is the whole
            // request, so the page pushes them down and scrolls instead.
            Controls.TextArea {
                objectName: "testRequestBox"
                Layout.fillWidth: true
                Layout.maximumWidth: Kirigami.Units.gridUnit * 28
                visible: testRequestToggle.visible && testRequestToggle.checked
                readOnly: true
                wrapMode: Text.WrapAnywhere
                textFormat: TextEdit.PlainText
                font.family: "monospace"
                Accessible.name: page.i18nContext.i18nc("@label", "The test question, exactly as it is sent")
                text: visible ? page.settings.capabilityRequest() : ""
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                visible: page.providerChanged && addressField.text.trim() !== ""
                text: page.i18nContext.i18nc("@info", "Save first; then you can test the connection. If you don't know the model's name, leave it empty: after saving, KassenSturz asks the provider which models it offers and you choose one.")
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                visible: page.justSaved
                text: page.i18nContext.i18nc("@info", "Saved on this computer.")
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                visible: page.notWritten
                text: page.i18nContext.i18nc("@info", "KassenSturz couldn't save these settings. Check that your settings folder can be written to, then save again.")
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                visible: page.keyRemoved
                text: page.i18nContext.i18nc("@info", "The key was removed from this computer.")
            }

            Controls.Label {
                Layout.maximumWidth: Kirigami.Units.gridUnit * 22
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                visible: page.unencryptedOff
                text: page.i18nContext.i18nc("@info", "Unencrypted connections are now off. Nothing is sent to the saved http:// address any more.")
            }
        }

        AiErrorMessage {
            Layout.fillWidth: true
            ai: page.ai
            result: page.saveResult
            offerUnencrypted: true
            onAllowUnencryptedClicked: page.allowUnencryptedNow()
        }

        AiErrorMessage {
            Layout.fillWidth: true
            ai: page.ai
            result: page.keyResult
        }

        AiErrorMessage {
            Layout.fillWidth: true
            ai: page.ai
            result: page.testResult
            offerV1: true
            offerUnencrypted: true
            onUseV1Clicked: page.useV1()
            onAllowUnencryptedClicked: page.allowUnencryptedNow()
        }

        // What a test found.
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Positive
            visible: page.testResult.models !== undefined
            text: visible ? Plain.plain(page.i18nContext.i18ncp("@info %1 is a number", "Connected. The provider offers %1 model.", "Connected. The provider offers %1 models.", page.testResult.models.length)) : ""
        }

        // What the model can do (D-294): calling functions and the size of
        // its context. Plain words, never a score.
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Positive
            visible: page.abilities.functions === "yes"
            text: page.i18nContext.i18nc("@info", "This model can call KassenSturz's functions, so the chat can look up the exact figures it needs.")
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Warning
            visible: page.abilities.functions === "no"
            text: page.i18nContext.i18nc("@info", "This model did not call the test function. The chat may not be able to look up figures with it; KassenSturz can then only give it a short overview of your accounts, and some questions cannot be answered exactly. A model that supports “tools” or “function calling” works best.")
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Information
            visible: page.abilities.functions === "no-consent"
            text: page.i18nContext.i18nc("@info", "To see whether this model can call functions, KassenSturz has to send it a short test question. Agree under “What is sent” first, then test the connection again.")
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Warning
            visible: page.abilities.functions === "failed"
            text: page.i18nContext.i18nc("@info", "The models were listed, but the test question for calling functions did not work:")
        }

        AiErrorMessage {
            Layout.fillWidth: true
            ai: page.ai
            result: page.abilities.functionsFailure ?? ({})
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Warning
            visible: page.abilities.contextSmall === true
            text: visible ? Plain.plain(page.i18nContext.i18nc("@info %1 is a number of tokens", "The provider says this model reads only %1 tokens at once, which is too little for the chat. In the program that runs the model, load it again with a context length of 32768 or more (65536 is better).", page.abilities.contextTokens)) : ""
        }

        Controls.Label {
            Layout.maximumWidth: Kirigami.Units.gridUnit * 22
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            visible: page.abilities.contextTokens !== undefined && page.abilities.contextTokens !== "" && page.abilities.contextSmall !== true
            text: visible ? page.i18nContext.i18nc("@info %1 is a number of tokens", "The provider says this model can read %1 tokens at once.", page.abilities.contextTokens) : ""
        }

        Controls.Label {
            Layout.maximumWidth: Kirigami.Units.gridUnit * 22
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            visible: page.abilities.functions !== undefined && page.abilities.functions !== "no-model" && page.abilities.contextTokens === ""
            text: page.i18nContext.i18nc("@info", "How much this model can read at once is not known: the provider's list does not say. If the chat says its working memory is too small, load the model with a context length of 32768 or more (65536 is better).")
        }

        // The consent: what is sent, and whether the user agreed.
        Kirigami.Heading {
            level: 2
            visible: page.hasProvider && !page.oneScreen
            text: page.i18nContext.i18nc("@title:group", "What is sent")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            visible: page.hasProvider && !page.oneScreen
            text: {
                switch (page.form.consent) {
                case "given":
                    return page.i18nContext.i18nc("@info %1 is a date", "You agreed on %1 to what KassenSturz sends to this provider. You can read it again, or take your agreement back; nothing is sent to this provider while it is withdrawn.", page.form.consentDay);
                case "missing":
                    // A consent in the file that can't be confirmed: say
                    // why the user is asked again (B-324).
                    if ((page.form.consentUnconfirmedDay ?? "") !== "") {
                        if (page.form.consentKeychainUnreadable) {
                            return page.i18nContext.i18nc("@info %1 is a date", "You agreed on %1, but KassenSturz can't read your password storage right now, so it can't confirm that agreement. Make sure the password storage (for example KWallet) is running and unlocked, then restart KassenSturz. Nothing is sent to this provider until the agreement can be confirmed or you agree again.", page.form.consentUnconfirmedDay);
                        }
                        return page.i18nContext.i18nc("@info %1 is a date", "You agreed on %1, but KassenSturz can't confirm that agreement any more: it was kept only until KassenSturz closed, or it wasn't given in KassenSturz. Nothing is sent to this provider until you read what is sent and agree again.", page.form.consentUnconfirmedDay);
                    }
                    return page.i18nContext.i18nc("@info", "This provider is on another computer. Nothing is sent to it until you have read what KassenSturz sends and agreed.");
                default:
                    return page.i18nContext.i18nc("@info", "This provider is on this computer, so what you ask never leaves it and there is nothing to agree to.");
                }
            }
        }

        RowLayout {
            visible: page.hasProvider && page.form.consent !== "notNeeded" && !page.oneScreen
            spacing: Kirigami.Units.largeSpacing

            Controls.Button {
                text: Plain.plain(page.form.consent === "given"
                    ? page.i18nContext.i18nc("@action:button", "Read it again…")
                    : page.i18nContext.i18nc("@action:button", "Read what is sent and agree…"))
                icon.name: "view-readermode"
                onClicked: {
                    ActionLog.taken("AiSettingsPage_given")
                    consentDialog.show()
                }
            }

            Controls.Button {
                visible: page.form.consent === "given"
                text: page.i18nContext.i18nc("@action:button", "Take my agreement back")
                icon.name: "dialog-cancel"
                onClicked: {
                    ActionLog.taken("AiSettingsPage_takeAgreementBack")
                    page.notWritten = !page.settings.withdrawConsent();
                    page.reload();
                }
            }
        }

        // The user chose not to be shown each request to this provider
        // before it goes (D-935): a visible way back (D-936).
        Controls.Label {
            objectName: "askAgainLine"
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            visible: page.hasProvider && !page.oneScreen && page.form.consent === "given" && page.form.reviewOff === true
            text: page.i18nContext.i18nc("@info", "Requests to this provider are no longer shown to you before they are sent.")
        }

        Controls.Button {
            objectName: "askAgainButton"
            visible: page.hasProvider && !page.oneScreen && page.form.consent === "given" && page.form.reviewOff === true
            text: page.i18nContext.i18nc("@action:button show each request again before it is sent", "Ask again")
            icon.name: "view-visible"
            onClicked: {
                ActionLog.taken("AiSettingsPage_askAgain")
                page.notWritten = !page.settings.setReviewOff(false);
                page.reload();
            }
        }

        // A key kept for the provider can be removed without changing the
        // provider.
        Controls.Button {
            visible: page.hasProvider && (page.form.keyUse ?? "none") !== "none" && (page.form.keyUse ?? "none") !== "ask"
            text: page.i18nContext.i18nc("@action:button", "Remove the key from this computer")
            icon.name: "edit-delete"
            onClicked: {
                ActionLog.taken("AiSettingsPage_removeKeyComputer")
                page.removeKey()
            }
        }

        // What the AI may do (D-239, D-252): the grid of what it may read,
        // add, change and delete, for the chat and for the user's own AI
        // tools alike. Every change still waits for the user's confirm.
        Kirigami.Heading {
            level: 2
            text: page.i18nContext.i18nc("@title:group", "What the AI may do")
        }

        AiPermissionGrid {
            Layout.fillWidth: true
            ai: page.ai
            settings: page.settings
            onSaved: ok => page.notWritten = !ok
        }

        // What to do when the AI takes long (D-246). Kept as soon as it is
        // chosen, like the choices above.
        Kirigami.Heading {
            level: 2
            text: page.i18nContext.i18nc("@title:group", "When the AI takes long")
        }

        Controls.ComboBox {
            id: slowAnswerBox

            Layout.maximumWidth: Kirigami.Units.gridUnit * 28
            Accessible.name: page.i18nContext.i18nc("@label:listbox", "When the AI takes long to answer")
            textRole: "text"
            valueRole: "value"
            model: [
                { value: "timeout", text: page.i18nContext.i18nc("@item:inlistbox what to do when the AI takes long", "Stop waiting by itself after 5 minutes") },
                { value: "warn", text: page.i18nContext.i18nc("@item:inlistbox what to do when the AI takes long", "Keep waiting and warn me, so I can cancel") },
            ]
            Component.onCompleted: currentIndex = Math.max(0, indexOfValue(page.settings.slowAnswer()))
            onActivated: {
                ActionLog.taken("AiSettingsPage_whenAiTakes")
                page.notWritten = !page.settings.setSlowAnswer(currentValue);
                currentIndex = Math.max(0, indexOfValue(page.settings.slowAnswer()));
            }
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            font: Kirigami.Theme.smallFont
            text: page.i18nContext.i18nc("@info", "A model that runs on a slow computer can need minutes for one answer. With the second choice, KassenSturz shows a warning with a Cancel button above the question field after a minute and keeps waiting for up to an hour.")
        }

        // Which notices the chat shows (D-324). Kept as soon as it is
        // chosen. Warnings about numbers the AI made up and every error are
        // always shown.
        Kirigami.Heading {
            level: 2
            text: page.i18nContext.i18nc("@title:group", "Notices in the chat")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: page.i18nContext.i18nc("@info", "Choose which hints appear under the AI's answers. Warnings about numbers the AI may have made up, and error messages, always appear.")
        }

        Repeater {
            model: [
                { word: "overview", text: page.i18nContext.i18nc("@option:check", "Tell me when an answer comes from a short overview because the model cannot call functions") },
                { word: "cut", text: page.i18nContext.i18nc("@option:check", "Tell me when an answer was cut off or held back by the provider") },
                { word: "context", text: page.i18nContext.i18nc("@option:check", "Tell me when the AI may not have seen the whole chat") },
            ]

            delegate: Controls.CheckBox {
                required property var modelData

                text: Plain.plain(modelData.text)
                checked: page.settings.notice(modelData.word)
                onToggled: {
                    ActionLog.taken("AiSettingsPage_toggled")
                    page.notWritten = !page.settings.setNotice(modelData.word, checked);
                    checked = page.settings.notice(modelData.word);
                }
            }
        }

        // Which buttons appear in the chat panel (US11.3, #1452, D-1013).
        // Kept on this computer, hidden while AI is off (D-013).
        Kirigami.Heading {
            level: 2
            text: page.i18nContext.i18nc("@title:group", "Chat buttons")
        }

        AiChatButtonsSettings {
            id: chatButtonsSettings

            Layout.fillWidth: true
            ai: page.ai
            settings: page.settings
            onSaved: ok => page.notWritten = !ok
        }

        // The user's own notes for the AI (US7, #808): kept on this
        // computer, put into every chat as the user's own words. Nothing
        // is copied into them by itself; the AI can only suggest a line.
        // Folded under "Advanced" (B-393, D-868): most people never need
        // them, and an open text box here looked like the chat's.
        Controls.Button {
            text: page.i18nContext.i18nc("@action:button opens or closes the user's fixed notes for the AI", "Advanced: fixed notes for the AI")
            icon.name: page.notesShown ? "arrow-down" : "arrow-right"
            flat: true
            Accessible.description: page.notesShown
                ? page.i18nContext.i18nc("@info accessible state", "Open")
                : page.i18nContext.i18nc("@info accessible state", "Closed")
            onClicked: {
                ActionLog.taken("AiSettingsPage_toggleNotes")
                page.notesShown = !page.notesShown
            }
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            font: Kirigami.Theme.smallFont
            visible: !page.notesShown
            text: page.i18nContext.i18nc("@info", "Rarely needed. Closed until you open it.")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            visible: page.notesShown
            font.bold: true
            text: page.i18nContext.i18nc("@info", "These notes apply to every question, for example \"Answer briefly\". Ask your questions in the chat, not here.")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            visible: page.notesShown
            text: page.i18nContext.i18nc("@info", "Write down what the AI should know about you, for example \"Salary comes on the 28th\" or \"Corner Market is groceries\". The notes stay on this computer and go with every question you ask the AI in the chat, so they are sent to your AI provider too. Write no passwords or PINs. The AI never changes them by itself: it can suggest a line, and you decide. Your AI tools outside KassenSturz do not get them.")
        }

        Controls.TextArea {
            id: notesField

            visible: page.notesShown
            Layout.fillWidth: true
            Layout.preferredHeight: Kirigami.Units.gridUnit * 8
            wrapMode: TextEdit.Wrap
            textFormat: TextEdit.PlainText
            text: page.settings.notes()
            placeholderText: page.i18nContext.i18nc("@info:placeholder", "One note per line")
            Accessible.name: page.i18nContext.i18nc("@label accessible name", "Notes for the AI")
            onTextChanged: if (length > page.settings.notesLimit()) remove(page.settings.notesLimit(), length)
        }

        RowLayout {
            Layout.fillWidth: true
            visible: page.notesShown

            Controls.Button {
                text: page.i18nContext.i18nc("@action:button", "Save notes")
                icon.name: "document-save"
                enabled: notesField.text.trim() !== page.settings.notes()
                onClicked: {
                    ActionLog.taken("AiSettingsPage_saveNotes")
                    page.notWritten = !page.settings.setNotes(notesField.text);
                    notesField.text = page.settings.notes();
                }
            }

            Controls.Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignRight
                textFormat: Text.PlainText
                font: Kirigami.Theme.smallFont
                text: page.i18nContext.i18nc("@info %1 characters written, %2 the most allowed", "%1 of %2 characters", notesField.length, page.settings.notesLimit())
            }
        }

        // The user's own AI tools (D-035, D-219): they can read the book
        // once AI is on; preparing changes is a second, separate yes.
        Kirigami.Heading {
            level: 2
            text: page.i18nContext.i18nc("@title:group", "Your own AI tools")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: page.i18nContext.i18nc("@info", "AI programs on this computer that you set up to use KassenSturz can read the parts of your book you allowed above. If you allow it, they can also prepare the changes you allowed above. Their changes are shown in the chat sidebar, and nothing changes until you have read them and confirmed. KassenSturz must be open for that. After you switch this on or off, quit your AI program and start it again so it notices. How to set one up is explained in \"Connect an AI\" in the user guide.")
        }

        Controls.Switch {
            id: writeToolsSwitch

            text: page.i18nContext.i18nc("@option:check", "Let my AI tools prepare changes")
            checked: page.settings.writeTools()
            onToggled: {
                ActionLog.taken("AiSettingsPage_letAiTools")
                page.notWritten = !page.settings.setWriteTools(checked);
                checked = page.settings.writeTools();
                writeToolsProblem.problem = checked ? page.settings.writeToolsProblem() : "";
            }
        }

        // The switch is on, but the folder through which the AI tools hand
        // their changes over can't be used here (B-377): say so instead of
        // leaving every prepared change to fail in the AI program.
        Kirigami.InlineMessage {
            id: writeToolsProblem

            property string problem: writeToolsSwitch.checked ? page.settings.writeToolsProblem() : ""

            Layout.fillWidth: true
            type: Kirigami.MessageType.Warning
            visible: problem !== ""
            text: problem === "none" ? page.i18nContext.i18nc("@info", "On this system your AI tools can't prepare changes yet. They can still read the parts of your book you allowed above.") : page.i18nContext.i18nc("@info", "Your AI tools can't prepare changes right now: KassenSturz can't create or open its folder for them in your user data folder. Check that you may write there, for example that the disk isn't full, then switch this off and on again.")
        }

        // The bill folder (US5.13, D-739, D-990, D-997): both the built-in
        // chat and external AI tools can list and read bills here and suggest
        // linking a bill to its transaction. KassenSturz stores only the link
        // and never moves, changes or deletes files in this folder.
        Kirigami.Heading {
            level: 2
            text: page.i18nContext.i18nc("@title:group", "Bill folders")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: page.i18nContext.i18nc("@info", "You can link bills where you keep them, have KassenSturz file new bills, or use both options. Each option works on its own.")
        }

        Kirigami.Heading {
            level: 3
            text: page.i18nContext.i18nc("@title:group", "Link bills where you keep them")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: page.i18nContext.i18nc("@info", "Choose the folder where you keep your bills (PDF, PNG, JPEG or TIFF). If you allow \"Bills linked to transactions\", the chat or your external AI tools can suggest linking a bill to a transaction. When you confirm, the file stays where it is.")
        }

        Controls.Label {
            id: billFolderPath

            property string folder: page.settings.billFolder()
            property string refused: ""

            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            font.italic: folder === ""
            text: folder !== "" ? folder : page.i18nContext.i18nc("@info no bill folder is chosen", "No folder chosen.")
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            type: Kirigami.MessageType.Error
            visible: billFolderPath.refused !== ""
            text: billFolderPath.refused !== "" ? Plain.plain(page.folderReasonFor(billFolderPath.refused)) : ""
        }

        RowLayout {
            Controls.Button {
                text: page.i18nContext.i18nc("@action:button", "Choose folder…")
                icon.name: "folder-open"
                onClicked: {
                    ActionLog.taken("AiSettingsPage_chooseBillFolder")
                    billFolderDialog.open()
                }
            }

            Controls.Button {
                visible: billFolderPath.folder !== ""
                text: page.i18nContext.i18nc("@action:button", "Remove")
                icon.name: "edit-clear"
                onClicked: {
                    ActionLog.taken("AiSettingsPage_removeBillFolder")
                    page.notWritten = !page.settings.removeBillFolder();
                    billFolderPath.refused = "";
                    billFolderPath.folder = page.settings.billFolder();
                }
            }
        }

        // The receipt inbox (US7, #333, D-752, D-990, D-997): bills dropped
        // into the inbox can be read by both the built-in chat and external
        // AI tools, and are moved into the archive when the user confirms.
        // Two folders through the system's folder chooser, shown by their
        // real path (B-267).
        Kirigami.Heading {
            level: 3
            text: page.i18nContext.i18nc("@title:group", "Have KassenSturz file new bills")
        }

        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: page.i18nContext.i18nc("@info", "Put new bills in the inbox. If you allow \"Bills filed from the inbox\", the chat or your external AI tools can suggest a matching transaction. When you confirm, KassenSturz moves the bill to the archive and links it to the transaction. Undo puts the bill back. Copying a file directly into the archive creates no link.")
        }

        Repeater {
            model: [
                {
                    which: "inbox",
                    label: page.i18nContext.i18nc("@label", "Inbox for new bills"),
                    title: page.i18nContext.i18nc("@title:window", "Choose the inbox for new bills")
                },
                {
                    which: "archive",
                    label: page.i18nContext.i18nc("@label", "Archive for filed bills"),
                    title: page.i18nContext.i18nc("@title:window", "Choose the archive for filed bills")
                }
            ]

            ColumnLayout {
                id: receiptRow

                required property var modelData
                property string folder: page.settings.receiptFolder(modelData.which)
                property string refused: ""

                Layout.fillWidth: true

                Controls.Label {
                    Layout.fillWidth: true
                    font.bold: true
                    textFormat: Text.PlainText
                    text: receiptRow.modelData.label
                }

                Controls.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    font.italic: receiptRow.folder === ""
                    text: receiptRow.folder !== "" ? receiptRow.folder : page.i18nContext.i18nc("@info no folder is chosen", "No folder chosen.")
                }

                Kirigami.InlineMessage {
                    Layout.fillWidth: true
                    type: Kirigami.MessageType.Error
                    visible: receiptRow.refused !== ""
                    text: receiptRow.refused !== "" ? Plain.plain(page.folderReasonFor(receiptRow.refused)) : ""
                }

                RowLayout {
                    Controls.Button {
                        text: page.i18nContext.i18nc("@action:button", "Choose folder…")
                        icon.name: "folder-open"
                        onClicked: {
                            ActionLog.taken("AiSettingsPage_chooseReceiptFolder")
                            receiptDialog.open()
                        }
                    }

                    Controls.Button {
                        visible: receiptRow.folder !== ""
                        text: page.i18nContext.i18nc("@action:button", "Remove")
                        icon.name: "edit-clear"
                        onClicked: {
                            ActionLog.taken("AiSettingsPage_removeReceiptFolder")
                            page.notWritten = !page.settings.removeReceiptFolder(receiptRow.modelData.which);
                            receiptRow.refused = "";
                            receiptRow.folder = page.settings.receiptFolder(receiptRow.modelData.which);
                            chatButtonsSettings.refreshInboxConfigured();
                        }
                    }
                }

                // The system's folder chooser: in the Flatpak and the snap
                // the file chooser portal, which grants this one folder.
                Dialogs.FolderDialog {
                    id: receiptDialog

                    title: receiptRow.modelData.title
                    onAccepted: {
                        ActionLog.taken("AiSettingsPage_receiptFolderChosen")
                        receiptRow.refused = page.settings.setReceiptFolder(receiptRow.modelData.which, selectedFolder);
                        receiptRow.folder = page.settings.receiptFolder(receiptRow.modelData.which);
                        chatButtonsSettings.refreshInboxConfigured();
                    }
                }
            }
        }
    }

    function folderReasonFor(code: string): string {
        switch (code) {
        case "settings.inbox-archive-nested":
            return page.i18nContext.i18nc("@info", "The inbox and the archive must be two separate folders, neither inside the other, and not KassenSturz's own folder or your book's folder. Please choose another folder.");
        case "folder.too-broad":
            return page.i18nContext.i18nc("@info", "Please choose a folder inside your home folder, for example one just for your bills.");
        case "settings.not-written":
            return page.i18nContext.i18nc("@info", "The setting couldn't be saved. Check that your settings folder can be written to, then try again.");
        default:
            return page.i18nContext.i18nc("@info", "KassenSturz can't use this folder. Please choose another one.");
        }
    }

    // The system's folder chooser: in the Flatpak the file chooser portal,
    // which grants the app this one folder (D-739).
    Dialogs.FolderDialog {
        id: billFolderDialog

        title: page.i18nContext.i18nc("@title:window", "Choose your bill folder")
        onAccepted: {
            ActionLog.taken("AiSettingsPage_billFolderChosen")
            billFolderPath.refused = page.settings.setBillFolder(selectedFolder);
            billFolderPath.folder = page.settings.billFolder();
        }
    }

    Kirigami.Dialog {
        id: consentDialog

        // Whether the user has agreed already for the saved provider.
        readonly property bool given: page.form.consent === "given"

        // While it is given, the dialog ends only with one of its two
        // buttons, so no way out of it leaves the user unsure whether the
        // agreement still stands (B-319).
        showCloseButton: !given
        closePolicy: given ? Controls.Popup.NoAutoClose : Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutside

        function show() {
            page.sample = ({});
            exampleShown.checked = false;
            leaveOut.text = "";
            open();
        }

        function agree() {
            page.notWritten = !page.settings.giveConsent();
            close();
            page.reload();
            if (!page.notWritten) {
                page.afterConsent();
            }
        }

        function showSample() {
            page.sample = page.settings.sample(leaveOut.text);
        }

        title: page.i18nContext.i18nc("@title:window", "What KassenSturz sends to this provider")
        padding: Kirigami.Units.largeSpacing
        preferredWidth: Kirigami.Units.gridUnit * 30
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: page.i18nContext.i18nc("@action:button", "I agree")
                icon.name: "dialog-ok"
                onTriggered: {
                    ActionLog.taken("AiSettingsPage_iAgree")
                    consentDialog.agree()
                }
            },
            // While a consent is given (the dialog read again, or shown
            // again after saving), leaving it without agreeing takes the
            // consent back, and the button says so: "Not now" never leaves
            // an agreement standing behind it (B-319, AGENTS.md §8).
            Kirigami.Action {
                text: consentDialog.given
                    ? page.i18nContext.i18nc("@action:button", "Take my agreement back")
                    : page.i18nContext.i18nc("@action:button", "Not now")
                icon.name: "dialog-cancel"
                onTriggered: {
                    ActionLog.taken("AiSettingsPage_notNow")
                    if (consentDialog.given) {
                        ActionLog.taken("AiSettingsPage_takeAgreementBack")
                        page.notWritten = !page.settings.withdrawConsent();
                        page.reload();
                    }
                    consentDialog.close()
                }
            }
        ]

        ColumnLayout {
            spacing: Kirigami.Units.largeSpacing

            // What is sent, in the same words the chat shows before
            // agreeing (B-314).
            AiConsentStatement {
                Layout.fillWidth: true
                ai: page.ai
                settings: page.settings
                form: page.form
            }

            Controls.Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: page.i18nContext.i18nc("@info", "What the provider does with what it receives is up to the provider; read its privacy policy if you are unsure. Before each request goes, you can see exactly what it holds and leave words out. You can take your agreement back here at any time.")
            }

            Controls.CheckBox {
                id: exampleShown
                text: page.i18nContext.i18nc("@option:check", "Show an example of a request")
                onToggled: {
                    ActionLog.taken("AiSettingsPage_showExampleRequest")
                    if (checked) {
                        consentDialog.showSample();
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: exampleShown.checked
                spacing: Kirigami.Units.smallSpacing

                Controls.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: page.i18nContext.i18nc("@info", "This is the first request for a made-up question, exactly as KassenSturz would build it. Nothing is sent now. When the AI asks for information from your book, that is added to the next request.")
                }

                Controls.TextArea {
                    id: exampleText
                    Layout.fillWidth: true
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 12
                    readOnly: true
                    wrapMode: Text.WrapAnywhere
                    textFormat: TextEdit.PlainText
                    font.family: "monospace"
                    text: page.sample.text ?? ""
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Controls.TextField {
                        id: leaveOut
                        Layout.fillWidth: true
                        placeholderText: page.i18nContext.i18nc("@info:placeholder", "A word or phrase to leave out")
                        inputMethodHints: Qt.ImhNoPredictiveText
                        onAccepted: {
                            ActionLog.taken("AiSettingsPage_showSample")
                            consentDialog.showSample()
                        }
                    }

                    Controls.Button {
                        text: page.i18nContext.i18nc("@action:button", "Leave it out")
                        enabled: leaveOut.text.trim() !== ""
                        onClicked: {
                            ActionLog.taken("AiSettingsPage_leaveOut")
                            consentDialog.showSample()
                        }
                    }
                }

                Controls.Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    visible: page.sample.replaced !== undefined && leaveOut.text.trim() !== ""
                    text: page.i18nContext.i18ncp("@info %1 is a number", "Left out in %1 place.", "Left out in %1 places.", parseInt(page.sample.replaced ?? "0"))
                }

                AiErrorMessage {
                    Layout.fillWidth: true
                    ai: page.ai
                    result: page.sample.code !== undefined ? page.sample : ({})
                }
            }
        }
    }
}
