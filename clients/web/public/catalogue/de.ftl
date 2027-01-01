masthead-all-projects = Alle Projekte
masthead-views = Ansichten
view-write = Schreiben
view-read = Lesen
view-board = Pinnwand
view-outline = Gliederung
view-ideas = Ideen
view-comments = Kommentare
status-bar = Status

theme = Farbschema
theme-light = Hell
theme-system = Wie das System
theme-dark = Dunkel

language = Sprache
masthead-more = Mehr
masthead-this-project = Dieses Projekt
demo-note-label = Über diese Demo
demo-note-title = Demo
demo-note = Deine Arbeit bleibt nur in diesem Browser. Bitte nutze die Demo nicht für echte Arbeit.
demo-note-link = Zu weaveling.de
demo-note-afresh = Neu beginnen
demo-note-afresh-asked = Deine ganze Arbeit in der Demo löschen und neu beginnen?
demo-note-hide = Ausblenden
demo-note-show = Hinweis zur Demo zeigen
language-machine-translated = { $language } (maschinell übersetzt)

workspace-heading = Deine Projekte
workspace-tagline = Bring uns deine winzigen, zerbrechlichen Ideen für Geschichten, und wir helfen dir, sie zu einem großen Epos zu verweben.
loading = Wird geladen…
workspace-empty = Noch keine Projekte. Jedes Epos beginnt als kleines Durcheinander.
workspace-trash-link = Papierkorb, { $count } { $count ->
        [one] Projekt
       *[other] Projekte
    }

new-project-working-title = Ein Arbeitstitel…
new-project-create = Anlegen
new-project-dialog = Neues Projekt
new-project-confirm = Projekt anlegen
new-project-setting-up = Dein Projekt wird eingerichtet…

project-more-actions = Weitere Aktionen
project-rename = Umbenennen
project-trash = In den Papierkorb
project-rename-save = Speichern
project-rename-cancel = Abbrechen

trash-project-dialog = Dieses Projekt in den Papierkorb verschieben?
trash-project-fate = „{ $name }“ lässt sich 30 Tage lang aus dem Papierkorb wiederherstellen. Danach ist es für immer weg.
trash-project-confirm = In den Papierkorb
trash-heading = Papierkorb
trash-empty = Der Papierkorb ist leer.
trash-kept-until = Wiederherstellbar bis { $moment }
trash-gone-soon = { $days ->
        [one] In 1 Tag für immer weg
       *[other] In { $days } Tagen für immer weg
    }
trash-restore = Wiederherstellen
project-trash-lead = Gelöschte Szenen und Ideen dieses Projekts bleiben 30 Tage hier. Danach sind sie für immer weg.
project-trash-link = Papierkorb, { $count } { $count ->
        [one] gelöschter Eintrag
       *[other] gelöschte Einträge
    }
trashed-kind-scene = Szene
trashed-kind-idea = Idee
trashed-kind-comment = Kommentar
trashed-comment-untitled = Ein Kommentar ohne Text
trashed-within-reading-copy = In „{ $copy }“
trashed-within-comment = Eine Antwort
trashed-taken-along-comment = { $count ->
        [one] 1 Antwort
       *[other] { $count } Antworten
    }
trashed-private = Nur du
trashed-by = Gelöscht von { $who }
trash-delete-now = Jetzt löschen
asked-delete-now = Für immer löschen?
asked-delete-now-told = „{ $title }“ ist dann für immer weg. Das lässt sich nicht rückgängig machen.


details-title = Titel
details-work-language = Sprache des Werks
details-work-language-unset = Nicht festgelegt
details-work-language-hint = Die Sprache, in der dein Werk geschrieben ist. Silbentrennung und Anführungszeichen richten sich danach.
details-quotation = Anführungszeichen
details-quotation-as-the-language-has-it = Wie in der Sprache üblich, { $marks }
details-quotation-hint = Die Zeichen, die um wörtliche Rede gesetzt werden, wenn du " tippst.
details-description = Beschreibung
details-description-placeholder = Worum es im Werk geht, in ein paar Zeilen. Optional.

work-language-de = Deutsch
work-language-en = Englisch (English)
work-language-fr = Französisch (Français)
work-language-es = Spanisch (Español)
work-language-it = Italienisch (Italiano)
work-language-nl = Niederländisch (Nederlands)
work-language-pt = Portugiesisch (Português)
work-language-pl = Polnisch (Polski)
work-language-sv = Schwedisch (Svenska)
work-language-da = Dänisch (Dansk)
work-language-nb = Norwegisch (Norsk)
work-language-fi = Finnisch (Suomi)
work-language-cs = Tschechisch (Čeština)

project-details = Projektdetails
project-details-save = Speichern
project-details-changing-the-marks = Wechseln die Anführungszeichen von { $from } zu { $to }, werden sie in jeder Szene des Werks neu gesetzt. In einem langen Werk dauert das eine Weile.
project-details-back = Zurück
project-details-change-the-marks = Zeichen wechseln

restyling = Die Anführungszeichen werden neu gesetzt
restyling-waiting = Die Anführungszeichen werden neu gesetzt…
restyling-running = Die Anführungszeichen werden neu gesetzt: { $done } von { $total } { $total ->
        [one] Szene
       *[other] Szenen
    }.
restyling-finished = Jede Szene setzt jetzt { $marks }.
restyling-close = Schließen

problem-not-found =
    { $subject ->
        [account] Dieses Konto gibt es nicht mehr.
        [appearances] Diese Auftritte gibt es nicht mehr.
        [board] Diese Pinnwand gibt es nicht mehr.
        [comment] Diesen Kommentar gibt es nicht mehr.
        [idea] Diese Idee gibt es nicht mehr.
        [outline] Diese Gliederung gibt es nicht mehr.
        [project] Dieses Projekt gibt es nicht mehr.
        [refusal] Diese Meldung gibt es nicht mehr.
        [scene] Diese Szene gibt es nicht mehr.
        [word-counts] Diese Wortzahlen gibt es nicht mehr.
        [work] Dieses Werk gibt es nicht mehr.
        [copy] Diese Lesekopie gibt es nicht mehr.
       *[other] Das gibt es nicht mehr.
    }
problem-outdated =
    { $subject ->
        [appearances] Diese Auftritte wurden inzwischen von jemand anderem geändert. Schließ das hier und öffne es neu, um den aktuellen Stand zu sehen.
        [board] Diese Pinnwand wurde inzwischen von jemand anderem geändert. Schließ das hier und öffne sie neu, um den aktuellen Stand zu sehen.
        [idea] Diese Idee wurde inzwischen von jemand anderem geändert. Schließ das hier und öffne sie neu, um den aktuellen Stand zu sehen.
        [outline] Diese Gliederung wurde inzwischen von jemand anderem geändert. Schließ das hier und öffne sie neu, um den aktuellen Stand zu sehen.
        [project] Dieses Projekt wurde inzwischen von jemand anderem geändert. Schließ das hier und öffne es neu, um den aktuellen Stand zu sehen.
        [refusal] Diese Meldung wurde inzwischen von jemand anderem geändert. Schließ das hier und öffne sie neu, um den aktuellen Stand zu sehen.
        [scene] Diese Szene wurde inzwischen von jemand anderem geändert. Schließ das hier und öffne sie neu, um den aktuellen Stand zu sehen.
        [word-counts] Diese Wortzahlen wurden inzwischen von jemand anderem geändert. Schließ das hier und öffne sie neu, um den aktuellen Stand zu sehen.
       *[other] Das wurde inzwischen von jemand anderem geändert. Schließ das hier und öffne es neu, um den aktuellen Stand zu sehen.
    }
problem-overtaken = Jemand anderes hat das inzwischen geändert, deshalb ging es nicht.
problem-offline = Der Server ist gerade nicht erreichbar. Bitte versuch es gleich noch einmal.
problem-unexpected = Etwas Unerwartetes ist schiefgegangen. Bitte versuch es noch einmal.
problem-dismiss = Schließen

refused-project-id-invalid = Das ist keine gültige Projekt-ID.
refused-project-name-blank = Ein Projekt braucht einen Titel.
refused-project-name-control-character = Ein Titel darf keine Steuerzeichen enthalten.
refused-project-name-too-long = Ein Titel darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-project-not-yet-open = Dein Projekt wurde angelegt, lässt sich aber noch nicht öffnen. Gleich erscheint es in deiner Liste.
refused-work-language-not-a-tag = „{ $tag }“ ist kein Sprachkürzel wie „de“, „en“ oder „en-GB“.
refused-quotation-marks-unknown = Weaveling kennt die Anführungszeichen „{ $name }“ nicht.
refused-project-description-control-character = Eine Beschreibung darf außer Zeilenumbrüchen keine Steuerzeichen enthalten.
refused-project-description-too-long = Eine Beschreibung darf höchstens { $max } Zeichen lang sein, diese hat { $actual }.
refused-project-trashed = Dieses Projekt wurde inzwischen in den Papierkorb verschoben.
refused-project-not-trashed = Dieses Projekt liegt nicht im Papierkorb.
refused-not-an-owner = Das darf nur, wem dieses Projekt gehört.
refused-last-owner = Einem Projekt muss immer jemand gehören. Lass es zuerst noch jemand anderem gehören.
refused-not-a-member = Diese Person gehört nicht zu diesem Projekt.
refused-role-unknown = Eine solche Rolle gibt es in einem Projekt nicht.
refused-nobody-invited = Gib eine Adresse ein oder wähle jemanden zum Einladen.
refused-too-many-invited = Es lassen sich höchstens { $max } Personen auf einmal einladen.
refused-channel-not-offered = Diese Art von Benachrichtigung kommt nicht auf diesem Weg.
refused-member-leaving = Dieses Konto wird bald gelöscht, daher lässt sich seine Rolle nicht mehr ändern.
refused-not-an-author = Das darf nur, wer an diesem Projekt mitschreibt.
refused-reading-copy-moment-unreadable = Dieses Datum ließ sich nicht lesen.
refused-reading-copy-not-yours = Nur wer diese Kopie erstellt hat oder das Projekt besitzt, darf sie ändern.
refused-reading-copy-name-blank = Eine Kopie braucht einen Namen.
refused-reading-copy-name-control-character = Der Name einer Kopie darf keine Steuerzeichen enthalten.
refused-reading-copy-name-too-long = Der Name einer Kopie darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-reading-copy-outside-the-work = Was du teilen wolltest, ist nicht mehr im Werk, oder es endet, bevor es beginnt.
refused-reading-copy-open-beyond-deletion = Eine Kopie kann nicht offen bleiben, nachdem sie gelöscht ist.
refused-reading-copy-times-earlier = Die Daten einer Kopie können nur später werden.
refused-comment-text-blank = Ein Kommentar braucht ein paar Worte.
refused-comment-text-control-character = Ein Kommentar darf keine Steuerzeichen enthalten.
refused-comment-text-too-long = Ein Kommentar darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-comment-text-link-unsafe = Ein Link kann nur zu einer Webseite oder zu einer E-Mail-Adresse führen.
refused-comment-passage-empty = Wähle mindestens ein Zeichen des Textes aus, um es zu kommentieren.
refused-comment-text-link-too-long = Ein Link darf höchstens { $max } Zeichen lang sein.
refused-comment-text-too-many-mentions = Ein Kommentar kann höchstens { $max } Personen erwähnen.
refused-comment-passage-too-long = Diese Stelle ist zu lang. Wähle höchstens { $max } Zeichen aus.
refused-comment-passage-too-deep = Diese Stelle liegt zu tief im Text. Auf sie kann man nicht zeigen.
refused-comment-not-yours = Nur wer diesen Kommentar geschrieben hat, darf ihn ändern.
refused-comment-too-many-counted = Höchstens { $max } werden auf einmal abgefragt.
refused-comment-place-unnamed = Feedback wird zu Lesekopien, zu einem Projekt, zu Szenen oder zu Abschnitten abgefragt, zu genau einem davon.
refused-comment-status-unknown = Feedback ist offen oder erledigt; anderes wird nicht abgefragt.
refused-comment-seen-by-unknown = Kommentare sehen die Lesenden oder die Mitglieder; anderes wird nicht abgefragt.
refused-comment-within-no-project = Kommentare in einem Teil des Werks werden in einem Projekt abgefragt. Das Projekt fehlt.
refused-comment-order-unknown = Feedback wird nach ältestem oder neuestem zuerst aufgelistet.
refused-comment-subject-unknown = Feedback wird zu Lesekopien gegeben.
refused-comment-place-unknown = Eine Stelle im Text ist eine Szene oder ein Abschnitt.
refused-comment-giver-unknown = Feedback wird lokal oder von einem Konto gegeben.
refused-comment-reading-copy-closed = Diese Lesekopie ist geschlossen, darin kann kein Feedback mehr gegeben werden.
refused-comment-reading-copy-unknown = Diese Lesekopie wird noch eingerichtet. Versuche es gleich noch einmal.
refused-comment-marked-by-authors = Nur die Autor:innen und Eigentümer:innen des Projekts markieren Feedback als erledigt.
refused-comment-for-the-readers-by-authors = Nur die Autor:innen und Eigentümer:innen des Projekts schreiben Kommentare für die Lesenden.
refused-comment-only-me-by-members = Nur Mitglieder des Projekts schreiben Kommentare nur für sich.
refused-comment-no-readers-there = Nur die Mitglieder sehen, worauf sich dieser Kommentar bezieht. Er kann also nicht für die Lesenden sein.
refused-comment-reply-not-marked = Eine Antwort wird nie als erledigt markiert; markiere stattdessen den Kommentar, auf den sie antwortet.
refused-comment-replied-to-by-others = Jemand anderes hat auf diesen Kommentar geantwortet. Darum bleibt, wer ihn sieht.
refused-comment-reply-follows-its-thread = Eine Antwort sieht, wer den Kommentar sieht. Sie ändert sich nur mit ihm.
refused-comment-mention-unknown = Erwähnt werden kann nur, wer im Projekt ist.
refused-guests-purpose-blank = Sag, wofür der Link ist.
refused-guests-purpose-too-long = Wofür der Link ist, darf höchstens { $max } Zeichen lang sein.
refused-guests-purpose-control-character = Wofür der Link ist, muss in eine Zeile passen.
refused-guests-password-blank = Das Passwort muss etwas enthalten.
refused-guests-password-too-long = Das Passwort darf höchstens { $max } Zeichen lang sein.
refused-guests-nobody-may-join = Mindestens eine Person muss über den Link beitreten können.
refused-guests-too-many-people = Es lassen sich höchstens { $max } Personen auf einmal einladen.
refused-guests-not-for-an-address = Nur ein Link, der für eine E-Mail-Adresse gemacht wurde, lässt sich mailen.
refused-guests-subject-closed = Diese Kopie ist geschlossen, über einen neuen Link könnte niemand mehr beitreten.
refused-guests-invitations-for-authors = Nur die Eigentümer:innen und Autor:innen des Projekts teilen es über Links.
refused-guests-name-blank = Gib den Namen an, den die Autor:innen sehen.
refused-guests-name-too-long = Der Name kann höchstens { $max } Zeichen lang sein.
refused-guests-name-control-character = Der Name muss in eine Zeile passen.
refused-guests-email-invalid = Das sieht nicht nach einer E-Mail-Adresse aus.
refused-blocks-for-accounts = Das geht nur mit einem angemeldeten Konto.
refused-blocks-email-invalid = Das sieht nicht nach einer E-Mail-Adresse aus.
refused-blocks-tries-held-back = Für diese Adresse wurde schon mehrmals ein Link angefordert. Versuch es in ein paar Minuten noch einmal.
refused-blocks-not-blockable = Das lässt sich nicht blockieren: ein Projekt nur beim Einladen, diese Instanz nur beim Mailen.
refused-guests-password-wrong = Dieses Passwort passt nicht.
refused-guests-tries-held-back = Zu viele Versuche. Versuch es in ein paar Minuten noch einmal.
refused-guests-invitation-full = Alle, für die dieser Link gedacht war, sind beigetreten.
refused-guests-already-member = Du bist bereits Mitglied dieses Projekts und liest es dort.
refused-guests-shut-out = Die Autor:innen haben das für dich geschlossen.
refused-guests-no-session = Folge deinem eigenen Link, um wieder hereinzukommen.
refused-board-id-invalid = Das ist keine gültige Pinnwand-ID.
refused-idea-already-pinned = Diese Idee hängt schon an der Pinnwand.
refused-idea-not-pinned = Diese Idee hängt nicht an der Pinnwand.
refused-card-shapeless = Eine Karte braucht eine Breite und eine Höhe.
refused-card-out-of-reach = So weit hinaus oder so groß kann eine Karte nicht werden.
refused-board-discarded = Diese Pinnwand wurde inzwischen verworfen.
refused-idea-id-invalid = Das ist keine gültige Ideen-ID.
refused-idea-title-control-character = Der Titel einer Idee darf keine Steuerzeichen enthalten.
refused-idea-title-too-long = Der Titel einer Idee darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-idea-in-the-trash = Diese Idee liegt im Papierkorb. Stelle sie zuerst wieder her.
refused-idea-not-in-the-trash = Diese Idee liegt nicht mehr im Papierkorb.
refused-scene-in-the-trash = Diese Szene liegt im Papierkorb. Stelle sie zuerst wieder her.
refused-scene-not-in-the-trash = Diese Szene liegt nicht mehr im Papierkorb.
refused-outline-id-invalid = Das ist keine gültige Gliederungs-ID.
refused-section-title-control-character = Der Titel eines Abschnitts darf keine Steuerzeichen enthalten.
refused-section-title-too-long = Der Titel eines Abschnitts darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-outline-holds-no-such-kind = Eine Gliederung enthält Szenen und Ideen, sonst nichts.
refused-section-not-found = Diesen Abschnitt gibt es in der Gliederung nicht mehr.
refused-section-would-contain-itself = Ein Abschnitt kann nicht in sich selbst verschoben werden.
refused-section-neighbour-not-found = Das Element, nach dem es kommen soll, ist nicht mehr da.
refused-section-already-there = Dieser Abschnitt steht schon in der Gliederung.
refused-section-not-removed = Dieser Abschnitt lässt sich nicht mehr wiederherstellen.
refused-not-in-the-outline = Das steht nicht in der Gliederung.
refused-outline-discarded = Diese Gliederung wurde inzwischen verworfen.
refused-scene-id-invalid = Das ist keine gültige Szenen-ID.
refused-scene-title-control-character = Der Titel einer Szene darf keine Steuerzeichen enthalten.
refused-scene-title-too-long = Der Titel einer Szene darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-quotation-never-restyled = Die Anführungszeichen dieses Werks wurden nie neu gesetzt.

untitled = Ohne Titel
board = Pinnwand
board-not-on-it = Nicht an der Pinnwand · { $count }
board-waiting = Ideen, die nicht an der Pinnwand hängen
board-every-idea-pinned = Jede Idee hängt an der Pinnwand.
board-how-to-pin = Klick auf eine Idee, um sie dort anzupinnen, wo Platz ist.
board-pin = { $idea } anpinnen
board-actions = Aktionen für { $idea }
board-rename = { $idea } umbenennen
board-open = { $idea } öffnen
board-unpin = { $idea } abnehmen
idea-asked = Was ist die Idee?
board-zoom = Zoom
board-zoom-out = Verkleinern
board-zoom-reset = Zoom zurücksetzen
board-zoom-in = Vergrößern
tray = Ablage
inspector = Inspektor
inspector-idea-name = Name der Idee
inspector-appears-in = Kommt vor in
inspector-appears-nowhere = Noch nicht im Werk. Kein Abschnitt und keine Szene verwendet sie.
board-resize =
    { $side ->
        [top] Größe von { $idea } oben ändern
        [bottom] Größe von { $idea } unten ändern
        [left] Größe von { $idea } links ändern
        [right] Größe von { $idea } rechts ändern
        [top-left] Größe von { $idea } oben links ändern
        [top-right] Größe von { $idea } oben rechts ändern
        [bottom-left] Größe von { $idea } unten links ändern
        [bottom-right] Größe von { $idea } unten rechts ändern
       *[other] Größe von { $idea } ändern
    }
drawer-close =
    { $drawer ->
        [tray] Ablage schließen
        [contents] Inhaltsverzeichnis schließen
        [comments] Kommentare schließen
       *[other] Schließen
    }
drawer-resize =
    { $drawer ->
        [tray] Breite der Ablage ändern
        [contents] Breite des Inhaltsverzeichnisses ändern
        [comments] Kommentare anpassen
       *[other] Breite ändern
    }

scene-empty = Leer
outline-manuscript = Manuskript
outline-the-manuscript = Das Manuskript
outline-nothing-yet = Noch nichts im Werk. Leg einen Abschnitt an, um zu beginnen.
outline-add-section = Abschnitt anlegen
outline-not-in-the-work = Nicht im Werk · { $count }
outline-scenes = Szenen
outline-ideas = Ideen
outline-fold = { $section } einklappen
outline-section = Abschnitt { $section }
outline-actions = Aktionen für { $section }
outline-move = { $section } verschieben
outline-move-earlier = { $section } nach vorn
outline-move-later = { $section } nach hinten
outline-promote = { $section } eine Ebene höher
outline-demote = { $section } eine Ebene tiefer
outline-write-in = In { $section } schreiben
outline-remove = { $section } entfernen
outline-take-out = { $name } aus dem Werk nehmen
outline-scenes-waiting = Szenen, die nicht im Werk stehen
outline-every-scene-placed = Jede Szene hat ihren Platz im Werk.
outline-ideas-waiting = Ideen, die nicht im Werk stehen
outline-place = { $name } einordnen
outline-how-to-place = Zieh sie auf einen Abschnitt, oder klick sie an und dann dorthin, wo sie hin soll. Eine Szene wird Teil des Werks. Eine Idee wird zur Notiz daneben.
renamed-meanwhile = Inzwischen umbenannt
renamed-meanwhile-told = Während du diesen Titel bearbeitet hast, hat jemand anderes ihn in „{ $theirs }“ umbenannt. Deiner lautet „{ $mine }“.
renamed-meanwhile-theirs = Ihren übernehmen
renamed-meanwhile-mine = Meinen behalten

ideas = Ideen
ideas-capture = Festhalten
ideas-empty = Noch keine Ideen. Schieß eine Idee rein und schau, wohin sie führt.
idea-opening = Wird geöffnet…

work = Das Werk
writing-sides = Seiten des Werks
writing-side-work = Das Werk
writing-side-loose = Nicht im Werk
writing-every-scene-placed = Jede Szene steht im Werk.
heading-untitled = Abschnitt ohne Titel
heading-first = Der erste Abschnitt deines Werks
heading-next = Ein neuer Abschnitt
scene-invitation = Eine leere Szene. Fang an zu schreiben…
scene-text = Text der Szene
scene-next = Eine neue Szene
scene-an-empty-one = Eine leere Szene
status-focus = Fokusmodus
status-focus-hint = Fokusmodus (Strg+Umschalt+F)
undo-hint = Rückgängig (Strg+Z)
redo-hint = Wiederholen (Strg+Y)
status-more = Mehr
writing-settings = Schreibeinstellungen
count-whole-work = Das ganze Werk zählen
count-section = Den Abschnitt zählen, in dem du schreibst
count-section-shown = Den gezeigten Abschnitt zählen
digit-group = { "." }
words =
    { $count ->
        [one] { $shown } Wort
       *[other] { $shown } Wörter
    }
words-not-in-the-work = { $words } nicht im Werk
words-in-the-work = { $words } im Werk
words-in-section = { $words } in „{ $section }“
words-in-this-section = { $words } in diesem Abschnitt
saving = Wird gespeichert…
all-saved = Alles gespeichert
setting-spelling = Rechtschreibung prüfen
setting-spelling-hint = Unterstreicht Wörter, die das Wörterbuch des Browsers nicht kennt.
setting-justified = Blocksatz
setting-justified-hint = Setzt die Zeilen auf beiden Seiten bündig wie eine gedruckte Seite und trennt Wörter in der Sprache des Werks.
setting-typewriter = Schreibmaschinenmodus
setting-typewriter-hint = Hält die Zeile, in der du schreibst, in der Mitte des Fensters.
settings-close = Schließen
contents = Inhalt
this-scene = Diese Szene
where-you-are = Wo du bist
path = Pfad
path-home = Startseite
path-fold = Der Rest des Pfads
section-shown = Gezeigter Abschnitt
section-shown-whole-work = Das ganze Werk
path-invitation = Einladung
path-missing = Nicht gefunden
quiet-rearranged = Jemand anderes hat das Werk rund um „{ $section }“ umgestellt.
quiet-removed = Jemand anderes hat „{ $section }“ entfernt.
quiet-overtaken = Jemand anderes hat das Werk inzwischen geändert, deshalb ging das nicht. Du siehst jetzt den aktuellen Stand.
going-back = Zurück zu der Stelle, an der du aufgehört hast

move-scene = Szene verschieben
drag-to-move = Zum Verschieben ziehen
scene-actions = Szenenaktionen
menu-rename = Umbenennen
menu-take-out = Aus dem Werk nehmen
menu-bring-in = Ins Werk holen…
menu-share-copy = Teilen…
menu-delete-scene = Szene löschen
section-actions = Abschnittsaktionen
menu-nest = Unter den vorigen Abschnitt einrücken
menu-lift = Eine Ebene herausrücken
menu-remove-section = Abschnitt entfernen
add-here = Hier einfügen
menu-new-scene = Neue Szene
menu-new-section = Neuer Abschnitt
menu-new-top-level-section = Neuer Abschnitt auf oberster Ebene
menu-bring-back = Szene zurückholen…
scene-title = Szenentitel
menu-button-title = { $menu } ({ $keys })
keys-tab = Tab
keys-shift-tab = Umschalt+Tab
keys-shift-f10 = Umschalt+F10
cancel = Abbrechen
wizard-step = Schritt { $step } von { $count } · { $named }
wizard-next = Weiter
wizard-back = Zurück
asked-keep-writing = Weiterschreiben
answer-delete = Löschen
answer-remove = Entfernen
answer-show-it = Zeigen
answer-discard = Verwerfen
answer-put-at-end = Ans Ende des Werks stellen
answer-take-out = Aus dem Werk nehmen
answer-move-to-trash = In den Papierkorb
removed-meanwhile = Inzwischen entfernt
removed-meanwhile-told-unnamed = Jemand anderes hat „{ $section }“ entfernt. Deine Szene findest du jetzt bei den Szenen, die nicht im Werk stehen.
removed-meanwhile-told = Jemand anderes hat „{ $section }“ entfernt. Deine Szene „{ $scene }“ findest du jetzt bei den Szenen, die nicht im Werk stehen.
place-gone = Ihr Platz ist weg
place-gone-scene = Jemand anderes hat die Stelle entfernt, an die deine neue Szene kommen sollte. Sie beginnt mit „{ $begins }“.
place-gone-section = Jemand anderes hat das Element entfernt, nach dem dein neuer Abschnitt „{ $section }“ kommen sollte.
renamed-meanwhile-heading-told = Während du diese Überschrift bearbeitet hast, hat jemand anderes sie in „{ $theirs }“ umbenannt. Deine lautet „{ $mine }“.
asked-remove-section = Diesen Abschnitt entfernen?
asked-remove-section-told = Seine Szenen werden aus dem Werk genommen, aber nicht gelöscht. Du findest sie bei den Szenen, die nicht im Werk stehen. Die Abschnitte darin rücken eine Ebene nach oben.
asked-remove-chosen = Das Gewählte entfernen?
chosen-scenes =
    { $scenes ->
        [one] { $scenes } Szene ist gewählt.
       *[other] { $scenes } Szenen sind gewählt.
    }
chosen-sections =
    { $sections ->
        [one] { $sections } Abschnitt ist gewählt.
       *[other] { $sections } Abschnitte sind gewählt.
    }
chosen-both =
    { $scenes ->
        [one] { $scenes } Szene
       *[other] { $scenes } Szenen
    } und { $sections ->
        [one] { $sections } Abschnitt
       *[other] { $sections } Abschnitte
    } sind gewählt.
chosen-whole = Jeder Abschnitt wird zusammen mit den Abschnitten darin und all ihren Szenen entfernt.
chosen-ways-work = Nimmst du sie aus dem Werk, kommen die Szenen zu denen, die nicht im Werk stehen. Legst du sie in den Papierkorb, kannst du sie dort 30 Tage lang wiederherstellen.
chosen-ways-loose = Legst du sie in den Papierkorb, kannst du sie dort 30 Tage lang wiederherstellen.
placing = Ins Werk holen
placing-told-unnamed = Die Szene kommt ans Ende des Abschnitts, den du wählst.
placing-told = „{ $scene }“ kommt ans Ende des Abschnitts, den du wählst.
placing-sections = Abschnitte des Werks
bring-back = Szene zurückholen
looking = Wird gesucht…
bring-back-none = Jede Szene steht schon im Werk.
bring-back-told = Diese Szenen stehen nicht im Werk. Die gewählte kommt dorthin, wo du geklickt hast.
bring-back-find = Szene suchen
bring-back-no-match = Keine Szene passt.

contents-unfold-all = Alles aufklappen
contents-fold-all = Alles einklappen
contents-not-done = { $count ->
        [one] 1 Kommentar offen
       *[other] { $count } Kommentare offen
    }
contents-unfold = { $section } aufklappen
reading-reading = Du liest
reading-live = Das Werk, wie es jetzt ist
reading-live-mark = Live
reading-what-to-read = Was du liest
reading-copies = Lesekopien · { $count }
reading-no-copies = Noch keine Lesekopien.
reading-copy = Lesekopie
copy-by-you = Du
copy-by-a-former-member = Ein ehemaliges Mitglied
comments = Kommentare
comments-nothing-yet = Zu dieser Kopie wurde noch nichts gesagt.
comments-nobody-reads = Noch liest niemand diese Kopie
comments-nobody-reads-comment-first = Bevor du sie teilst, kannst du Kommentare für deine Lesenden hinterlassen. Erkläre eine Entscheidung oder bitte um genaues Feedback. Markiere eine Stelle, wähle Kommentieren und dann Die Lesenden.
comments-your-drafts = Deine Entwürfe · { $count }
comments-your-drafts-named = Deine Entwürfe
comments-drafts-only-you = nur du siehst sie
comments-delete = Löschen
comments-delete-draft = Diesen Entwurf löschen
comments-on-section = Zu „{ $section }“
comments-on-scene = Zu einer Szene in „{ $section }“
comments-on-whole = Zur ganzen Kopie
comments-quote = „{ $quote }“
comments-show-in-the-text = Im Text zeigen
comments-comment-on-whole = Die ganze Kopie kommentieren
comments-comment-on-section = „{ $section }“ kommentieren
comments-comment-on-this-scene = Diese Szene kommentieren
comments-comment-on-passage = Kommentieren
comments-new-draft = Ein neuer Entwurf
comments-comment = Kommentieren
comments-new-comment = Ein neuer Kommentar
comments-not-kept = Dein Kommentar wurde nicht gespeichert. Versuch es noch einmal.
comments-seen-by = Sichtbar für
comments-seen-by-anyone = Alle
comments-seen-by-members = Die Mitglieder
comments-seen-by-readers = Die Lesenden
comments-seen-by-you-and-the-authors = Du und die Autor:innen
comments-seen-by-only-me = Nur ich
comments-seen-by-readers-hint = Sobald du ihn abschickst, sehen alle Lesenden dieser Kopie den Kommentar, auch Gäste. Sie können darauf antworten.
comments-seen-by-only-me-hint = Nur du siehst ihn, auch nach dem Absenden.
comments-seen-by-held = Jemand anderes hat geantwortet. Darum bleibt, wer ihn sieht.
comments-your-comment = Dein Kommentar
comments-your-comment-placeholder = Was denkst du?
comments-save-draft = Entwurf speichern
comments-change = Ändern
comments-change-draft = Diesen Entwurf ändern
comments-submit = { $count ->
        [one] 1 Kommentar abschicken
       *[other] { $count } Kommentare abschicken
    }
comments-submit-hint = Sobald du sie abschickst, sehen alle im Projekt sie.
comments-submit-hint-readers = Sobald du sie abschickst, sehen die Mitglieder sie. Die für die Lesenden sehen alle Lesenden dieser Kopie, auch Gäste.
comments-reply-read-by-the-guest = { $guest } ist Gast und liest deine Antwort mit.
comments-reply-reaches-guests-named = Gäste dieser Kopie sehen deine Antwort nur, wenn du sie mit @ nennst.
comments-reply-seen-by-authors = Nur du und die Autor:innen sehen deine Antwort.
comments-submit-asked = Feedback abschicken?
comments-submit-fate = { $count ->
        [one] Sobald du ihn abschickst, sehen alle im Projekt deinen Kommentar. Du kannst ihn danach noch ändern oder löschen.
       *[other] Sobald du sie abschickst, sehen alle im Projekt deine { $count } Kommentare. Du kannst sie danach noch ändern oder löschen.
    }
comments-submit-fate-readers = { $count ->
        [one] Deinen Kommentar für die Lesenden sehen alle Lesenden dieser Kopie, auch Gäste.
       *[other] Deine { $count } Kommentare für die Lesenden sehen alle Lesenden dieser Kopie, auch Gäste.
    }
comments-submit-fate-only-me = { $count ->
        [one] Deinen Kommentar mit „Nur ich“ siehst nur du, auch nach dem Absenden.
       *[other] Deine { $count } Kommentare mit „Nur ich“ siehst nur du, auch nach dem Absenden.
    }
comments-submit-cancel = Noch nicht
comments-given = Kommentare · { $count }
comments-given-named = Gegebene Kommentare
comments-showing = Zeigen
comments-not-done = Offen · { $count }
comments-done = Erledigt · { $count }
comments-by-reader = Nach Person
comments-none-not-done = Nichts mehr offen.
comments-none-done = Noch nichts erledigt.
comments-you = Du
comments-by-a-former-member = Ein ehemaliges Mitglied
comments-erased = Kommentar gelöscht
comments-erased-writer = Gelöscht
comments-guest = Gast
comments-giver-guest = { $name } (Gast)
comments-edited = bearbeitet
comments-mark-done = Erledigt
comments-marked-done = Erledigt
comments-none-on-scene = Zu dieser Szene gibt es noch kein Feedback.
comments-on-the-scene = Zur ganzen Szene
comments-none-on-section = Zu diesem Abschnitt gibt es noch kein Feedback.
comments-on-the-section = Zum ganzen Abschnitt
comments-flag = { $count ->
        [one] 1 offener Kommentar zu dieser Szene
       *[other] { $count } offene Kommentare zu dieser Szene
    }
comments-flag-section = { $count ->
        [one] 1 offener Kommentar zu diesem Abschnitt
       *[other] { $count } offene Kommentare zu diesem Abschnitt
    }
comments-marks = Kommentare im Text
comments-marks-hide = Kommentare im Text ausblenden
comments-marks-show = Kommentare im Text zeigen
comments-open-in-copy = In der Kopie öffnen
comments-show-done = Erledigte zeigen · { $count }
comments-filter-pending = Offen
comments-filter-done = Erledigt
comments-filter-all = Alle
comments-newest-first = Neueste zuerst
comments-oldest-first = Älteste zuerst
comments-about = Betrifft
comments-about-anything = Alles
comments-about-copies = Lesekopien
comments-by = Von
comments-by-everyone = Allen
comments-in-copy = in „{ $copy }“
comments-kind-text = Text
comments-whole-work = Das ganze Werk
comments-none-yet = Noch keine Kommentare. Bitte deine Testleser:innen, eine Lesekopie zu kommentieren.
comments-to-reading = Zur Leseansicht
comments-show-more = Mehr zeigen
comments-pending-tab = { $count ->
        [one] 1 offener Kommentar
       *[other] { $count } offene Kommentare
    }
comments-given-since = { $count ->
        [one] Ein neuer Kommentar · Anzeigen
       *[other] { $count } neue Kommentare · Anzeigen
    }
comments-hide-done = Erledigte ausblenden
comments-mark-done-title = Als erledigt markieren
mark-card = Kommentare zu dieser Auswahl
mark-card-replies = { $count ->
        [one] 1 Antwort
       *[other] { $count } Antworten
    }
mark-card-done = erledigt
mark-card-more = { $count ->
        [one] 1 weiteres zu dieser Auswahl
       *[other] { $count } weitere zu dieser Auswahl
    }
mark-card-open = In der Spalte öffnen
mark-card-in-copy = In „{ $copy }“
mark-card-inspector = Im Inspektor zeigen
comments-mark-not-done-title = Als offen markieren
comments-change-comment = Diesen Kommentar ändern
comments-delete-comment = Diesen Kommentar löschen
comments-delete-yours-asked = Deinen Kommentar endgültig löschen?
comments-piece = Kommentar
comments-all = Alle Kommentare
comments-piece-not-there = Diesen Kommentar gibt es nicht, oder nicht mehr.
comments-on-its-page = Dieser Kommentar auf einer eigenen Seite, zum Verlinken
comments-open-page = Auf eigener Seite öffnen
comments-copy-link = Link kopieren
comments-mention-someone = Jemanden erwähnen
comments-replies-named = Antworten
comments-replies = { $count ->
        [one] 1 Antwort
       *[other] { $count } Antworten
    }
comments-hide-replies = Antworten ausblenden
comments-reply = Antworten
comments-reply-to-comment = Auf diesen Kommentar antworten
comments-reply-to-reply = Auf diese Antwort antworten
comments-send-reply = Antwort senden
comments-save-reply = Antwort speichern
comments-change-reply = Diese Antwort ändern
comments-delete-reply = Diese Antwort löschen
comments-delete-reply-asked = Deine Antwort endgültig löschen?
comments-delete-theirs-asked = Diesen Kommentar von { $who } endgültig löschen?
comments-delete-erased-asked = Diesen gelöschten Kommentar endgültig entfernen?
comments-delete-theirs-fate = Er ist dann für alle weg und lässt sich nicht zurückholen.
comments-delete-keep = Behalten
comments-delete-for-good = Endgültig löschen
comment-on-live = Dein Kommentar kommt in eine Lesekopie
comment-on-live-why = Das Werk ändert sich laufend, deshalb werden Kommentare in einer Lesekopie gesammelt: dem ganzen Werk, eingefroren, wie es gerade ist. Alle im Projekt finden sie bei den Kopien, und du wechselst hinein. Dein Kommentar beginnt als Entwurf, den nur du siehst; schick ihn mit anderen ab, wenn du so weit bist.
comment-on-live-name = Name der Kopie
comment-on-live-open = Offen für Feedback
comment-on-live-open-until = 30 Tage, bis { $day }
comment-on-live-deleted = Gelöscht mit ihren Kommentaren
comment-on-live-deleted-on = nach 90 Tagen, am { $day }
comment-on-live-later = Du kannst die Kopie später umbenennen und beide Daten verlängern.
comment-on-live-make = Kopie erstellen und Entwurf behalten
comment-on-live-passage-changed = Die Szene hat sich geändert, bevor die Kopie erstellt wurde, deshalb gilt dein Entwurf der ganzen Szene. Markiere die Stelle erneut, um sie zu kommentieren.
copy-extent-work = das ganze Werk
copy-extent-sections = { $count ->
        [one] ein Abschnitt
       *[other] { $count } Abschnitte
    }
copy-extent-scenes = { $count ->
        [one] eine Szene
       *[other] { $count } Szenen
    }
copy-open-until = Offen bis { $day }
copy-open-no-end = Offen, ohne Ende
copy-closed-since = Geschlossen am { $day }
copy-deleted-on = Gelöscht am { $day }
copy-kept = Bleibt für immer
copy-not-done = { $count } offen
copy-your-drafts = { $count ->
        [one] 1 Entwurf von dir
       *[other] { $count } Entwürfe von dir
    }
copy-line-frozen = Eingefroren am { $day }
copy-line-open-until = offen bis { $day }
copy-line-open-no-end = offen ohne Ende
copy-line-closed = geschlossen seit { $day }
copy-line-deleted = gelöscht am { $day }
copy-line-kept = bleibt für immer
copy-tools = Mehr zu dieser Kopie
reading-set-up = Wie sich der Text liest
reading-text-size = Textgröße
reading-text-size-small = Klein
reading-text-size-medium = Mittel
reading-text-size-large = Groß
reading-text-size-larger = Größer
reading-font = Schrift
reading-font-sans = Ohne Serifen
reading-font-serif = Mit Serifen
reading-line-width = Zeilenbreite
reading-line-width-narrow = Schmal
reading-line-width-medium = Mittel
reading-line-width-wide = Breit
reading-line-spacing = Zeilenabstand
reading-line-spacing-tight = Eng
reading-line-spacing-normal = Normal
reading-line-spacing-loose = Weit
reading-set-up-reset = Zurück zur Grundeinstellung
reading-back = Du bist wieder da, wo du aufgehört hast.
reading-back-in = Du bist wieder da, wo du aufgehört hast: in „{ $section }“.
reading-from-the-beginning = Von vorn beginnen
copy-read-percent = { $percent } % gelesen
copy-read-to-the-end = Bis zum Ende gelesen
copy-mark-read = Als gelesen markieren
copy-mark-not-read = Als ungelesen markieren
copy-rename = Umbenennen…
copy-delete = Löschen…
copy-rename-title = Kopie umbenennen
copy-rename-confirm = Umbenennen
copy-extend = Zeiten verlängern…
copy-extend-title = Zeiten verlängern
copy-extend-confirm = Verlängern
extend-as-is = Wie bisher
extend-7 = 7 Tage mehr
extend-30 = 30 Tage mehr
extend-90 = 90 Tage mehr
extend-365 = Ein Jahr mehr
copy-delete-title = Kopie löschen?
copy-delete-told = „{ $name }“ wird mit all ihren Kommentaren endgültig gelöscht. Das lässt sich nicht rückgängig machen.
copy-delete-confirm = Endgültig löschen
share-copy = Eine Lesekopie teilen
share-copy-intro = Die Kopie zeigt das Werk, wie es jetzt ist. Was du danach änderst, kommt nicht mehr hinein.
share-what = Was du teilst
share-whole = Das ganze Werk
share-sections = Abschnitte am Stück
share-sections-chosen = { $count ->
        [one] Ein Abschnitt gewählt. Hakst du einen weiter entfernten an, kommen die dazwischen mit.
       *[other] { $count } Abschnitte gewählt. Hakst du einen weiter entfernten an, kommen die dazwischen mit.
    }
share-sections-none = Hak die Abschnitte an, die du teilen willst.
share-scenes = Szenen am Stück
share-scenes-chosen = { $count ->
        [one] Eine Szene gewählt. Hakst du eine weiter entfernte an, kommen die dazwischen mit.
       *[other] { $count } Szenen gewählt. Hakst du eine weiter entfernte an, kommen die dazwischen mit.
    }
share-scenes-none = Hak die Szenen an, die du teilen willst.
share-name = Name der Kopie
share-name-default = Lesekopie, { $day }
share-open = Offen für Rückmeldungen
share-open-7 = 7 Tage
share-open-30 = 30 Tage
share-open-90 = 3 Monate
share-open-no-end = Ohne Ende
share-open-until = Bis…
share-open-on = Offen bis
share-open-hint = Bis { $day }. Bis dahin können ihre Leser sie lesen und kommentieren.
share-open-hint-no-end = Ohne Ende. Ihre Leser können sie lesen und kommentieren, solange sie aufbewahrt wird.
share-kept = Mit ihren Kommentaren gelöscht
share-kept-90 = Nach 90 Tagen
share-kept-365 = Nach einem Jahr
share-kept-ever = Für immer behalten
share-kept-until = Am…
share-kept-on = Gelöscht am
share-kept-hint = Am { $day }. Bis dahin können Mitglieder sie und ihre Kommentare lesen.
share-kept-hint-ever = Bleibt für immer, mit ihren Kommentaren.
share-cancel = Abbrechen
share-make = Kopie erstellen
share-step-what = Was du teilst
share-step-how-long = Wie lange
share-step-who = Wer sie liest
share-whole-hint = Alles im Werk, wie es jetzt ist
share-sections-hint = Von einem Abschnitt bis zu einem anderen
share-scenes-hint = Von einer Szene bis zu einer anderen
share-summary-sections = { $count ->
        [one] 1 Abschnitt
       *[other] { $count } Abschnitte
    }
share-summary-scenes = { $count ->
        [one] 1 Szene
       *[other] { $count } Szenen
    }
share-summary = Was du gewählt hast
share-row-what = Geteilt
share-row-open = Offen bis
share-row-open-no-end = ohne Ende
share-row-kept = Gelöscht am
share-row-kept-ever = nie, bleibt für immer
share-row-change = Ändern
share-known-accounts = Bekannte Gäste mit Konto
share-no-mail-addresses = Diese Instanz verschickt keine Mails, darum lassen sich keine Adressen einladen. Wähle stattdessen bekannte Gäste beim Namen.
share-make-and-invite = Kopie erstellen und { $count } einladen
share-make-and-invite-nobody-yet = Kopie erstellen und einladen
share-then = Was passiert, wenn sie erstellt ist
share-now = Direkt mit Lesern teilen
share-now-hint = Alle Genannten bekommen einen eigenen Link. Er kommt per Mail oder als Benachrichtigung, wenn sie ein Konto haben.
share-now-hint-no-mail = Diese Instanz verschickt keine Mails. Du kannst nur bekannte Gäste mit Konto wählen. Sie bekommen eine Benachrichtigung.
share-now-unreachable = Diese Instanz verschickt keine Mails und kein bekannter Gast hat ein Konto. Noch kann niemand eingeladen werden.
share-only-make = Nur erstellen, ich möchte vorher kommentieren
share-only-make-hint = Noch wird niemand eingeladen. Teile die Kopie über ihr Menü, wenn deine Kommentare fertig sind.
share-made-invited = { $count ->
        [one] Die Kopie ist erstellt und 1 Person ist eingeladen.
       *[other] Die Kopie ist erstellt und { $count } Personen sind eingeladen.
    }
share-made-not-invited = Die Kopie ist erstellt, aber die Einladungen sind nicht rausgegangen. Lade sie über das Menü der Kopie ein.
this-section = Dieser Abschnitt
inspector-nothing-yet = Setz den Cursor in eine Szene oder eine Überschrift, um sie hier zu sehen.
inspector-section-removed = Dieser Abschnitt wurde entfernt.
pinned-ideas = Vermerkte Ideen
pinned-none = Hier sind keine Ideen vermerkt.
pin-an-idea = Idee vermerken
section-unpin = { $idea } lösen
drawn-from = Schöpft aus
drawn-from-none = Noch keine Ideen verknüpft.
link-an-idea = Idee verknüpfen
unlink-idea = Verknüpfung mit { $idea } lösen
pin-ideas = Ideen vermerken
ideas-to-pin = Ideen zum Vermerken
every-idea-pinned = Jede Idee dieses Projekts ist in der Gliederung schon vermerkt.
pin-ideas-confirm =
    { $count ->
        [0] Vermerken
        [1] Vermerken
       *[other] { $count } vermerken
    }
link-ideas = Ideen verknüpfen
ideas-to-link = Ideen zum Verknüpfen
every-idea-linked = Jede Idee dieses Projekts ist schon verknüpft.
link-ideas-confirm =
    { $count ->
        [0] Verknüpfen
        [1] Verknüpfen
       *[other] { $count } verknüpfen
    }
find-an-idea = Idee suchen
no-idea-matches = Keine Idee passt.

refusals = Änderungen, die nicht übernommen werden konnten
refusals-told = Diese Änderungen wurden gespeichert, aber nicht alle Teile von Weaveling haben sie erhalten. Behebe die Ursache und versuch es noch einmal, oder markiere sie als gesehen, um den Alarm abzuschalten. Eine Änderung, deren Liste seitdem neu aufgebaut wurde, kannst du entfernen. Die Liste enthält sie schon.
refusals-none = Hier gibt es nichts mehr zu sehen.
refusals-list = Abgewiesene Änderungen
close = Schließen
dialog-close = Dialog schließen
refusal-wordless = Eine Änderung ist nicht in allen Teilen von Weaveling angekommen.
refusal-given-up = Aufgegeben am { $when }
refusal-details = Details
refusal-listener = Empfänger
refusal-message = Nachricht
refusal-attempts = Versuche
refusal-reason = Grund
refusal-retry = Noch einmal versuchen
refusal-too-old = Diese Änderung ist älter als 30 Tage und wird nicht noch einmal versucht, weil es das, worum es ging, vielleicht nicht mehr gibt. Markiere sie als gesehen, um den Alarm abzuschalten.
refusal-acknowledge = Als gesehen markieren
alarm-note = Einige Änderungen konnten nicht übernommen werden.
alarm-show = Anzeigen
rebuilds = Neuaufbau
rebuilds-told = Listen werden aus dem Geschehenen geführt. Ändert eine Liste ihre Form, wird sie von vorn neu aufgebaut. Sie bleibt dabei nutzbar.
rebuilds-none = Noch ist keine Liste bekannt.
rebuilds-running = { $count ->
    [one] { $count } Liste wird neu aufgebaut
   *[other] { $count } Listen werden neu aufgebaut
}
rebuilds-all-up-to-date = { $count ->
    [one] Die eine Liste ist aktuell. Nichts wird neu aufgebaut.
   *[other] Alle { $count } Listen sind aktuell. Nichts wird neu aufgebaut.
}
rebuilds-more-up-to-date = { $count ->
    [one] { $count } weitere Liste ist aktuell
   *[other] { $count } weitere Listen sind aktuell
}
rebuilds-show-them = Zeigen
rebuilds-hide-them = Verbergen
rebuild = Neu aufbauen
rebuild-shape = Form { $shape }
rebuild-shape-changing = Form { $kept } → { $wanted }
rebuild-running = Läuft
rebuild-stuck = Hängt. Seit 10 Minuten geht nichts voran.
rebuild-waiting = Wartet darauf, dass { $owner } alles neu sendet
rebuild-failures = { $count ->
    [one] Fertig mit { $count } Fehler
   *[other] Fertig mit { $count } Fehlern
}
rebuild-up-to-date = Aktuell
rebuild-started-automatically = von selbst gestartet am { $when }, da diese Version Form { $shape } hat
rebuild-started-by-you = von dir gestartet am { $when }
rebuild-started-by-operator = von einer verwaltenden Person gestartet am { $when }
rebuild-progress = { $done } von etwa { $about }
rebuild-left = { $minutes ->
    [one] Noch etwa eine Minute
   *[other] Noch etwa { $minutes } Minuten
}
rebuild-failed = { $count ->
    [one] { $count } Eintrag ließ sich nicht neu aufbauen
   *[other] { $count } Einträge ließen sich nicht neu aufbauen
}
rebuilds-feature-projects = Projekte
rebuilds-feature-scenes = Szenen
rebuilds-feature-ideas = Ideen
rebuilds-feature-boards = Pinnwände
rebuilds-feature-outline = Gliederungen
rebuilds-feature-readings = Lesekopien
rebuilds-feature-comments = Feedback
rebuilds-feature-guests = Gäste
rebuilds-feature-invitations = Einladungen
rebuilds-feature-assets = Bilder
rebuilds-feature-blocks = Blockierungen
rebuilds-feature-notifications = Benachrichtigungen
rebuilds-feature-members = Mitglieder
rebuilds-feature-accounts = Konten
rebuild-of-project-catalog = Die Liste der Projekte
rebuild-of-project-restatement = Alle Projekte, neu gesendet auf Anfrage
rebuild-of-scene-catalog = Die Liste der Szenen
rebuild-of-idea-catalog = Die Liste der Ideen
rebuild-of-board-catalog = Die Liste der Pinnwände
rebuild-of-outline-catalog = Die Liste der Gliederungen
rebuild-of-reading-copy-catalog = Die Liste der Lesekopien
rebuild-of-comments-catalog = Die Liste des Feedbacks
rebuild-of-watch-catalog = Die Liste, wer was beobachtet
rebuild-of-guest-invitation-catalog = Die Liste der Einladungen für Gäste
rebuild-of-guest-catalog = Die Liste der beigetretenen Gäste
rebuild-of-known-project-guest-catalog = Die Gäste, die jedes Projekt kennt
rebuild-of-guest-project-names = Die Projektnamen für Gäste
rebuild-of-invitation-catalog = Die Liste der Einladungen
rebuild-of-invitation-project-names = Die Projektnamen für Einladungen
rebuild-of-asset-project-names = Die Projektnamen für Bilder
rebuild-of-block-project-names = Die Projektnamen für Blockierungen
rebuild-of-notice-catalog = Die Liste der Benachrichtigungen
rebuild-of-notification-project-names = Die Projektnamen für Benachrichtigungen
rebuild-of-member-catalog = Die Liste, wer in welchem Projekt arbeiten darf
rebuild-of-member-project-trash = Die Projekte im Papierkorb für Mitglieder
rebuild-of-account-catalog = Die Liste der Konten
rebuild-of-account-project-trash = Die Projekte im Papierkorb für Konten
rebuild-waiting-for-projects = Wartet darauf, dass alle Projekte neu gesendet werden
rebuild-started = gestartet am { $when }
toast-later = Später
toast-undo = Rückgängig
toast-open-trash = Papierkorb öffnen
toast-redo = Wiederholen
undone-in-scene = Rückgängig gemacht: eine Änderung in „{ $scene }“.
undone-in-scene-unnamed = Rückgängig gemacht: eine Änderung in einer Szene.
redone-in-scene = Wiederholt: eine Änderung in „{ $scene }“.
redone-in-scene-unnamed = Wiederholt: eine Änderung in einer Szene.
undo-scene-gone = Die Änderung war in einer Szene, die es nicht mehr gibt. Sie wurde nicht rückgängig gemacht.
redo-scene-gone = Die Änderung war in einer Szene, die es nicht mehr gibt. Sie wurde nicht wiederholt.
undone-moved = { $shape ->
    [named] Rückgängig gemacht: „{ $scene }“ verschoben.
    [unnamed] Rückgängig gemacht: eine Szene verschoben.
   *[several] Rückgängig gemacht: { $count } Szenen verschoben.
}
redone-moved = { $shape ->
    [named] Wiederholt: „{ $scene }“ verschoben.
    [unnamed] Wiederholt: eine Szene verschoben.
   *[several] Wiederholt: { $count } Szenen verschoben.
}
undo-moved-since = { $shape ->
    [named] „{ $scene }“ wurde inzwischen verschoben. Der Schritt wurde nicht rückgängig gemacht.
    [unnamed] Die Szene wurde inzwischen verschoben. Der Schritt wurde nicht rückgängig gemacht.
   *[several] Die Szenen wurden inzwischen verschoben. Der Schritt wurde nicht rückgängig gemacht.
}
redo-moved-since = { $shape ->
    [named] „{ $scene }“ wurde inzwischen verschoben. Der Schritt wurde nicht wiederholt.
    [unnamed] Die Szene wurde inzwischen verschoben. Der Schritt wurde nicht wiederholt.
   *[several] Die Szenen wurden inzwischen verschoben. Der Schritt wurde nicht wiederholt.
}
undone-section = { $kind ->
    [added] Rückgängig gemacht: „{ $section }“ hinzugefügt.
    [nested] Rückgängig gemacht: „{ $section }“ eingerückt.
    [lifted] Rückgängig gemacht: „{ $section }“ herausgerückt.
   *[renamed] Rückgängig gemacht: zurück in „{ $section }“ umbenannt.
}
redone-section = { $kind ->
    [added] Wiederholt: „{ $section }“ hinzugefügt.
    [nested] Wiederholt: „{ $section }“ eingerückt.
    [lifted] Wiederholt: „{ $section }“ herausgerückt.
   *[renamed] Wiederholt: in „{ $section }“ umbenannt.
}
undo-section-since = { $kind ->
    [filled] In „{ $section }“ steht inzwischen etwas. Der Schritt wurde nicht rückgängig gemacht.
    [renamed] „{ $section }“ wurde inzwischen umbenannt. Der Schritt wurde nicht rückgängig gemacht.
   *[moved] „{ $section }“ wurde inzwischen verschoben. Der Schritt wurde nicht rückgängig gemacht.
}
redo-section-since = { $kind ->
    [renamed] „{ $section }“ wurde inzwischen umbenannt. Der Schritt wurde nicht wiederholt.
   *[moved] „{ $section }“ wurde inzwischen verschoben. Der Schritt wurde nicht wiederholt.
}
undo-section-gone = Die Änderung war in einem Abschnitt, den es nicht mehr gibt. Sie wurde nicht rückgängig gemacht.
redo-section-gone = Die Änderung war in einem Abschnitt, den es nicht mehr gibt. Sie wurde nicht wiederholt.
redo-added-since = Die Stelle des Abschnitts gibt es nicht mehr. Der Schritt wurde nicht wiederholt.
undone-removed = { $shape ->
    [named] Rückgängig gemacht: „{ $section }“ entfernt.
    [sections] Rückgängig gemacht: { $count } Abschnitte entfernt.
   *[chosen] Rückgängig gemacht: das Ausgewählte entfernt.
}
redone-removed = { $shape ->
    [named] Wiederholt: „{ $section }“ entfernt.
    [sections] Wiederholt: { $count } Abschnitte entfernt.
   *[chosen] Wiederholt: das Ausgewählte entfernt.
}
undo-removed-since = Dort wurde inzwischen etwas geändert. Der Schritt wurde nicht rückgängig gemacht.
redo-removed-since = Dort wurde inzwischen etwas geändert. Der Schritt wurde nicht wiederholt.
undone-trashed = { $shape ->
    [named] Rückgängig gemacht: „{ $scene }“ gelöscht.
    [unnamed] Rückgängig gemacht: eine Szene gelöscht.
   *[several] Rückgängig gemacht: { $count } Szenen gelöscht.
}
redone-trashed = { $shape ->
    [named] Wiederholt: „{ $scene }“ gelöscht.
    [unnamed] Wiederholt: eine Szene gelöscht.
   *[several] Wiederholt: { $count } Szenen gelöscht.
}
undo-trashed-since = { $shape ->
    [named] „{ $scene }“ liegt nicht mehr im Papierkorb. Der Schritt wurde nicht rückgängig gemacht.
    [unnamed] Die Szene liegt nicht mehr im Papierkorb. Der Schritt wurde nicht rückgängig gemacht.
   *[several] Die Szenen liegen nicht mehr im Papierkorb. Der Schritt wurde nicht rückgängig gemacht.
}
redo-trashed-since = { $shape ->
    [named] „{ $scene }“ wurde inzwischen gelöscht. Der Schritt wurde nicht wiederholt.
    [unnamed] Die Szene wurde inzwischen gelöscht. Der Schritt wurde nicht wiederholt.
   *[several] Die Szenen wurden inzwischen gelöscht. Der Schritt wurde nicht wiederholt.
}
scene-trashed = „{ $scene }“ liegt jetzt im Papierkorb. Dort kannst du die Szene 30 Tage lang wiederherstellen.
scene-trashed-unnamed = Die Szene liegt jetzt im Papierkorb. Dort kannst du sie 30 Tage lang wiederherstellen.
scene-being-written = { $who } schreibt gerade in dieser Szene. Du kannst sie danach löschen.
scene-being-written-unnamed = Jemand anderes schreibt gerade in dieser Szene. Du kannst sie danach löschen.
idea-delete = Idee löschen
comments-trashed = Der Kommentar liegt jetzt im Papierkorb. Dort kannst du ihn 30 Tage lang wiederherstellen.
comments-reply-trashed = Die Antwort liegt jetzt im Papierkorb. Dort kannst du sie 30 Tage lang wiederherstellen.
comments-restore-refused = Der Kommentar ließ sich nicht zurückholen. Stelle ihn im Papierkorb wieder her.
idea-trashed = „{ $idea }“ liegt jetzt im Papierkorb. Dort kannst du die Idee 30 Tage lang wiederherstellen.
idea-trashed-unnamed = Die Idee liegt jetzt im Papierkorb. Dort kannst du sie 30 Tage lang wiederherstellen.
scenes-trashed = { $count ->
        [one] 1 Szene liegt jetzt im Papierkorb. Dort kannst du sie 30 Tage lang wiederherstellen.
       *[other] { $count } Szenen liegen jetzt im Papierkorb. Dort kannst du sie 30 Tage lang wiederherstellen.
    }
updated-note = Weaveling wurde aktualisiert.
updated-reload = Neu laden
updated-view-hint = Dieser Tab läuft noch mit der Version davor. Lade die Seite neu, um diese Ansicht zu öffnen.
refusals-refused-by = Abgewiesen von
refusals-every-listener = Alle Empfänger · { $count }
refusals-shown = Was gezeigt wird
refusals-not-acknowledged = Noch nicht gesehen
refusals-all = Alle
refusals-matching = { $count } abgewiesen, insgesamt.
refusals-matching-by = { $count } abgewiesen von { $listener }.
refusals-too-old = { $count ->
        [one] Eine davon ist zu alt für einen neuen Versuch.
       *[other] { $count } davon sind zu alt für einen neuen Versuch.
    }
refusals-try-all = Alle { $count } noch einmal versuchen
refusals-showing = { $shown } von { $count } angezeigt
refusals-more = 20 weitere anzeigen
refusals-settled = { $count ->
    [one] { $count } wird nicht mehr gebraucht.
   *[other] { $count } werden nicht mehr gebraucht.
}
refusals-settled-why = Ihre Liste wurde neu aufgebaut, seit sie aufgegeben wurden. Sie enthält diese Änderungen schon. Darum kannst du sie gefahrlos entfernen.
refusals-let-go-all = Alle { $count } entfernen
refusal-rebuilt-since = die Liste wurde seitdem neu aufgebaut und enthält diese Änderung
refusal-let-go = Entfernen
refusals-try-all-asked = { $count ->
        [one] Eine Änderung noch einmal versuchen?
       *[other] { $count } Änderungen noch einmal versuchen?
    }
refusals-try-all-by = Sie gehen zurück an { $listener }, die älteste zuerst. Weist er eine wieder ab, kommt sie nach fünf weiteren Versuchen hierher zurück.
refusals-try-all-each = Jede geht zurück an den Empfänger, der sie abgewiesen hat, die älteste zuerst. Wird eine wieder abgewiesen, kommt sie nach fünf weiteren Versuchen hierher zurück.
refusals-try-all-too-old = { $count ->
        [one] Eine ist zu alt für einen neuen Versuch. Sie bleibt in der Liste, bis du sie als gesehen markierst.
       *[other] { $count } sind zu alt für einen neuen Versuch. Sie bleiben in der Liste, bis du sie als gesehen markierst.
    }
refusal-by-accept-taken-up-invitation = Jemand hat eine Einladung angenommen, aber sie wird noch als offen angezeigt. Niemand wurde dem Projekt hinzugefügt, in das sie einlud.
refusal-by-accounts-remember-trashed-projects = Der Teil für Konten hat nicht erfahren, dass ein Projekt in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Vielleicht nimmt jemand eine Einladung in das Projekt an, während es im Papierkorb liegt. Oder eine Einladung funktioniert nicht, nachdem das Projekt wiederhergestellt wurde.
refusal-by-appearances-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Vorkommen angekommen. Vielleicht sehen die falschen Leute, wo die Ideen des Projekts vorkommen.
refusal-by-appearances-remember-standing = Der Teil für Vorkommen hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Wo seine Ideen vorkommen, wird vielleicht angezeigt, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-assets-let-guests-see = Ein Gast, der beigetreten ist, ist nicht beim Teil für Bilder angekommen. Er sieht die Bilder der Lesekopie nicht, der er beigetreten ist.
refusal-by-assets-remember-operators = Eine Änderung daran, wer diese Weaveling-Instanz verwaltet, ist nicht beim Teil für Bilder angekommen. Wer sie nicht mehr verwaltet, kann vielleicht noch Speichergrenzen festlegen. Oder wer sie neu verwaltet, kann es vielleicht nicht.
refusal-by-keep-refusals = Eine abgewiesene Änderung konnte hier nicht festgehalten werden. Sie wird so lange erneut versucht, bis es klappt.
refusal-by-refusals-remember-operators = Eine Änderung daran, wer diese Weaveling-Instanz verwaltet, ist nicht beim Teil für abgewiesene Änderungen angekommen. Wer sie nicht mehr verwaltet, sieht sie vielleicht noch. Oder wer sie neu verwaltet, sieht sie vielleicht nicht.
refusal-by-refusals-remember-rebuilds = Ein fertiger Neuaufbau einer Liste ist nicht beim Teil für abgewiesene Änderungen angekommen. Änderungen, die der Neuaufbau unnötig gemacht hat, werden nicht als erledigt gezeigt. Darum kannst du sie nicht entfernen.
refusal-by-keep-list-rebuilds = Wie der Neuaufbau einer Liste steht, konnte hier nicht festgehalten werden. Unter Neuaufbau kann die Liste einen alten Stand zeigen, bis sie sich wieder ändert. Versuch es noch einmal.
refusal-by-rebuilds-remember-operators = Eine Änderung daran, wer diese Weaveling-Instanz verwaltet, ist nicht beim Teil für neu aufgebaute Listen angekommen. Wer sie nicht mehr verwaltet, sieht sie vielleicht noch. Oder wer sie neu verwaltet, sieht sie vielleicht nicht.
refusal-by-assets-remember-people = Die Registrierung oder Löschung eines Kontos ist nicht beim Teil für Bilder angekommen. Die Speicherübersicht zeigt vielleicht nicht Namen und Adresse des Kontos, oder sie zeigt noch ein gelöschtes Konto.
refusal-by-assets-remember-pictures = Das neue Bild eines Kontos oder sein Entfernen ist nicht beim Teil für Bilder angekommen. Das Bild ist vielleicht noch vor dem Löschen geschützt. Oder es wird nicht gelöscht, obwohl darum gebeten wurde.
refusal-by-assets-remember-project-names = Der neue Name eines Projekts oder seine Löschung ist nicht beim Teil für Bilder angekommen. Die Speicherübersicht zeigt vielleicht einen alten Namen oder noch ein gelöschtes Projekt.
refusal-by-assets-remember-reading-copy-images = Welche Bilder eine Lesekopie zeigt, ist nicht beim Teil für Bilder angekommen. Ein Bild ist vielleicht noch vor dem Löschen geschützt, obwohl keine Kopie es zeigt. Oder es ist nicht geschützt, obwohl eine Kopie es zeigt.
refusal-by-assets-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Bilder angekommen. Vielleicht können die falschen Leute die Bilder des Projekts sehen oder hochladen. Dasselbe gilt für die eigenen Bilder eines Kontos.
refusal-by-assets-remember-scene-images = Welche Bilder eine Szene zeigt, ist nicht beim Teil für Bilder angekommen. Ein Bild ist vielleicht noch vor dem Löschen geschützt, obwohl keine Szene es zeigt. Oder es ist nicht geschützt, obwohl eine Szene es zeigt.
refusal-by-assets-remember-standing = Der Teil für Bilder hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Seine Bilder werden vielleicht angezeigt, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-assets-sweep-deleted-owner = Die Bilder eines gelöschten Projekts oder Kontos wurden nicht gelöscht. Sie belegen weiter Speicher.
refusal-by-blocks-block-projects-for-addresses = Eine Adresse hat ein Projekt gebeten, sie nicht wieder einzuladen, aber der Teil für Blockierungen hat es nicht erfahren. Das Projekt kann diese Adresse vielleicht wieder einladen.
refusal-by-blocks-forget-deleted-accounts = Die Löschung eines Kontos ist nicht beim Teil für Blockierungen angekommen. Seine Blockierungen behalten seine ID, und der Hashwert seiner Adresse bleibt bekannt.
refusal-by-blocks-remember-account-addresses = Ein Konto hat sich registriert, aber der Teil für Blockierungen hat seine Adresse nicht erfahren. Was die Adresse blockiert hat, gehört weiter der Adresse und hält deren Projekte weiter fern. Das Konto findet es aber nicht unter Blockiert.
refusal-by-blocks-remember-projects = Das Anlegen, der neue Name oder die Löschung eines Projekts ist nicht beim Teil für Blockierungen angekommen. Das Projekt lässt sich vielleicht noch nicht blockieren, zeigt bei den Blockierungen einen alten Namen oder bleibt nach dem Löschen blockiert.
refusal-by-boards-remember-deleted-projects = Der Teil für Pinnwände hat nicht erfahren, dass ein Projekt gelöscht wurde. Deshalb lässt sich vielleicht noch eine Pinnwand für dieses Projekt öffnen.
refusal-by-boards-remember-projects-of-ideas = Der Teil für Pinnwände hat nicht erfahren, zu welchem Projekt eine neue Idee gehört. Deshalb könnte eine Pinnwand eines anderen Projekts diese Idee anpinnen.
refusal-by-boards-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Pinnwände angekommen. Vielleicht können die falschen Leute die Pinnwände des Projekts sehen oder Ideen daran anpinnen.
refusal-by-boards-remember-standing = Der Teil für Pinnwände hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Seine Pinnwände lassen sich vielleicht zeigen oder ändern, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-broadcast-board-changes = Eine Änderung wurde nicht an die Leute geschickt, die sie gerade offen haben.
refusal-by-broadcast-idea-changes = Eine Änderung an einer Idee wurde nicht an die Leute geschickt, die ihr Projekt gerade offen haben.
refusal-by-broadcast-membership-changes = Eine Änderung wurde nicht an die Leute geschickt, die sie gerade offen haben.
refusal-by-broadcast-outline-changes = Eine Änderung wurde nicht an die Leute geschickt, die sie gerade offen haben.
refusal-by-broadcast-project-changes = Eine Änderung wurde nicht an die Leute geschickt, die sie gerade offen haben.
refusal-by-catalogue-account = Eine Änderung an einem Konto ist nicht in der Liste der Konten angekommen.
refusal-by-catalogue-board = Eine Pinnwand ist nicht in der Liste der Pinnwände angekommen.
refusal-by-catalogue-comments = Feedback wurde geschrieben, geändert, gelöscht oder getilgt, aber die Feedbacklisten zeigen es nicht.
refusal-by-catalogue-guest = Ein Gast ist beigetreten, sein eigener Link wurde erneut geschickt, er wurde umbenannt, ausgeschlossen oder wieder hereingelassen, aber die Liste der beigetretenen Gäste zeigt es nicht. Vielleicht kommt er über seinen eigenen Link nicht herein, oder der alte lässt ihn noch herein. Oder er steht unter dem früheren Namen in der Liste, oder als hereingelassen oder ausgeschlossen, obwohl er das nicht mehr ist.
refusal-by-catalogue-guest-invitation = Eine Einladung für Gäste wurde erstellt, genutzt oder zurückgezogen, aber die Liste der Einladungen einer Kopie zeigt es nicht.
refusal-by-catalogue-idea = Eine Änderung an einer Idee ist nicht in der Liste der Ideen angekommen.
refusal-by-catalogue-invitation = Eine Änderung an einer Einladung ist nicht in der Liste der Einladungen unter Instanz verwalten angekommen.
refusal-by-catalogue-known-project-guest = Ein bekannter Gast eines Projekts ist beigetreten, hat zugestimmt, wurde kontaktiert oder umbenannt, ist gegangen oder wurde vergessen, aber die Liste der bekannten Gäste des Projekts zeigt es nicht. Er steht vielleicht unter einem alten Namen oder an falscher Stelle in der Liste. Oder er wird zu früh oder zu spät vergessen.
refusal-by-catalogue-members = Eine Änderung an den Mitgliedern eines Projekts ist nicht in der Liste angekommen, wer in welchem Projekt arbeiten darf.
refusal-by-catalogue-notice = Eine Benachrichtigung, die vermerkt, geschlossen oder über einen Weg versucht wurde, ist nicht in der Benachrichtigungsliste des Kontos angekommen.
refusal-by-catalogue-outline = Eine Gliederung ist nicht in der Liste der Gliederungen angekommen.
refusal-by-catalogue-project = Eine Änderung an einem Projekt ist nicht in deiner Projektliste angekommen.
refusal-by-catalogue-reading-copy = Eine Lesekopie ist nicht in der Liste der Kopien eines Projekts angekommen. Vielleicht fehlt sie in der Liste, zeigt einen alten Namen oder alte Daten, oder steht nach dem Löschen noch darin.
refusal-by-catalogue-scene = Der Name einer Szene in der Gliederung wurde nicht aktualisiert.
refusal-by-start-project-rebuilds = Ein Neuaufbau der Listen mit Angaben zu Projekten wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-start-scene-rebuilds = Ein Neuaufbau einer Liste von Szenen wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-start-idea-rebuilds = Ein Neuaufbau der Liste der Ideen wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-start-board-rebuilds = Ein Neuaufbau der Liste der Pinnwände wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-start-outline-rebuilds = Ein Neuaufbau der Liste der Gliederungen wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-start-reading-rebuilds = Ein Neuaufbau der Liste der Lesekopien wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-start-comments-rebuilds = Ein Neuaufbau der Feedbacklisten und der Liste, wer was beobachtet, wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-start-guest-rebuilds = Ein Neuaufbau einer Liste beim Teil für Gäste wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-finish-guest-rebuilds = Alle Projekte wurden neu gesendet, aber die Projektnamen beim Teil für Gäste sind nicht als neu aufgebaut markiert. Versuch es noch einmal.
refusal-by-start-invitation-rebuilds = Ein Neuaufbau einer Liste beim Teil für Einladungen wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-finish-invitation-rebuilds = Alle Projekte wurden neu gesendet, aber die Projektnamen beim Teil für Einladungen sind nicht als neu aufgebaut markiert. Versuch es noch einmal.
refusal-by-start-asset-rebuilds = Ein Neuaufbau der Projektnamen beim Teil für Bilder wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-finish-asset-rebuilds = Alle Projekte wurden neu gesendet, aber die Projektnamen beim Teil für Bilder sind nicht als neu aufgebaut markiert. Versuch es noch einmal.
refusal-by-start-block-rebuilds = Ein Neuaufbau der Projektnamen beim Teil für Blockierungen wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-finish-block-rebuilds = Alle Projekte wurden neu gesendet, aber die Projektnamen beim Teil für Blockierungen sind nicht als neu aufgebaut markiert. Versuch es noch einmal.
refusal-by-start-notification-rebuilds = Ein Neuaufbau einer Liste beim Teil für Benachrichtigungen wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-finish-notification-rebuilds = Alle Projekte wurden neu gesendet, aber die Projektnamen beim Teil für Benachrichtigungen sind nicht als neu aufgebaut markiert. Versuch es noch einmal.
refusal-by-start-member-rebuilds = Ein Neuaufbau einer Liste beim Teil für Mitglieder wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-finish-member-rebuilds = Alle Projekte wurden neu gesendet, aber die Projekte im Papierkorb beim Teil für Mitglieder sind nicht als neu aufgebaut markiert. Versuch es noch einmal.
refusal-by-start-account-rebuilds = Ein Neuaufbau einer Liste beim Teil für Konten wurde angefordert, aber nicht gestartet. Versuch es noch einmal.
refusal-by-finish-account-rebuilds = Alle Projekte wurden neu gesendet, aber die Projekte im Papierkorb beim Teil für Konten sind nicht als neu aufgebaut markiert. Versuch es noch einmal.
refusal-by-catalogue-watches = Jemand beobachtet etwas nun oder nicht mehr, aber die Liste, wer was beobachtet, zeigt es nicht.
refusal-by-decline-invitation = Eine Einladung wurde abgelehnt, wird aber noch als offen angezeigt. Entweder hat die eingeladene Person sie abgelehnt, oder sie wurde nicht mehr gebraucht, weil die Adresse schon ein Konto hat.
refusal-by-delete-abandoned-project = Ein Projekt hat keine Mitglieder mehr, weil das Konto seines letzten Mitglieds gelöscht wurde. Das Projekt wurde aber nicht gelöscht. Es und sein Inhalt bleiben gespeichert, obwohl niemand sie nutzen kann.
refusal-by-delete-reading-copies-of-deleted-project = Die Lesekopien eines gelöschten Projekts wurden nicht gelöscht. Jede bleibt bis zu ihrem Löschtag gespeichert, oder für immer.
refusal-by-delete-scenes-of-deleted-project = Die Szenen eines gelöschten Projekts wurden nicht entfernt. In diesem Projekt lassen sich vielleicht noch neue Szenen anlegen.
refusal-by-detach-deleted-scene = Eine gelöschte Szene ließ sich nicht aus der Gliederung nehmen.
refusal-by-detach-deleted-idea = Eine gelöschte Idee ließ sich nicht aus der Gliederung nehmen.
refusal-by-detach-everywhere = Eine gelöschte Idee oder eine gelöschte Szene ließ sich nicht aus der Gliederung nehmen.
refusal-by-detach-gone-attachments = Eine gelöschte Idee oder eine gelöschte Szene ließ sich nicht aus der Gliederung nehmen.
refusal-by-disband-members-of-deleted-project = Die Mitglieder eines gelöschten Projekts wurden nicht daraus entfernt. Wem es gehört, kann vielleicht noch Leute hinein einladen.
refusal-by-discard-boards-of-deleted-project = Die Pinnwand eines gelöschten Projekts wurde nicht entfernt.
refusal-by-delete-ideas-of-deleted-project = Die Ideen eines gelöschten Projekts wurden nicht entfernt.
refusal-by-discard-outlines-of-deleted-project = Die Gliederung eines gelöschten Projekts wurde nicht entfernt.
refusal-by-comments-drop-drafts-of-deleted-account = Die Entwürfe eines gelöschten Kontos wurden nicht verworfen. Ihr Text bleibt gespeichert, obwohl niemand sie mehr abschicken oder finden kann.
refusal-by-comments-drop-drafts-of-guests-gone = Der Ausschluss eines Gastes ist endgültig geworden, oder er wurde vergessen, aber der Teil für Feedback hat es nicht erfahren. Seine Entwürfe in der Kopie, der er beigetreten war, bleiben erhalten, obwohl sie nie jemand sehen wird.
refusal-by-comments-erase-comments-of-deleted-account = Wer ein gelöschtes Konto hatte, bat darum, die eigenen Kommentare zu löschen, aber sie wurden nicht gelöscht. Was die Person gegeben hat, zeigt noch ihren Text, ohne ihren Namen.
refusal-by-comments-erase-comments-of-guests-forgotten = Ein Gast wurde vergessen und bat darum, seine Kommentare zu löschen, aber der Teil für Feedback hat es nicht erfahren. Was er gegeben hat, zeigt noch seinen Text, ohne seinen Namen.
refusal-by-comments-erase-orphaned = Feedback zu einer gelöschten Kopie oder einem gelöschten Kommentar wurde nicht getilgt. Sein Text bleibt gespeichert, obwohl es niemand mehr finden kann.
refusal-by-comments-settle-left-by-writer-gone = Feedback von jemandem, der gegangen ist, wurde nicht wie gewünscht bereinigt. Sein Text oder der Name kann noch gespeichert sein.
refusal-by-comments-let-guests-in = Ein Gast, der beigetreten ist, ist nicht beim Teil für Feedback angekommen. Er kann vielleicht kein Feedback zu der Lesekopie geben, der er beigetreten ist.
refusal-by-comments-remember-account-names = Die Registrierung oder Löschung eines Kontos ist nicht beim Teil für Feedback angekommen. Sein Feedback nennt vielleicht niemanden, der es gegeben hat, oder noch ein gelöschtes Konto.
refusal-by-comments-keep-outlines = Die Gliederung eines Werks ist nicht beim Teil für Kommentare angekommen. Die Kommentar-Ansicht grenzt einen Abschnitt vielleicht noch auf das ein, was er vorher enthielt.
refusal-by-comments-remember-guest-names = Ein Gast, der beigetreten ist, umbenannt oder vergessen wurde, ist nicht beim Teil für Feedback angekommen. Sein Feedback steht ohne Namen, unter dem früheren Namen oder noch unter dem Namen eines vergessenen Gastes.
refusal-by-comments-remember-known-project-guests = Ein bekannter Gast eines Projekts ist beigetreten, hat zugestimmt, ist gegangen oder wurde vergessen, aber der Teil für Feedback hat es nicht erfahren. Ein Gast wird vielleicht zum Erwähnen angeboten, obwohl er seine Zustimmung zurückgezogen hat. Oder er wird nicht angeboten, obwohl er zugestimmt hat.
refusal-by-comments-remember-reading-copies = Eine Lesekopie wurde erstellt, verlängert oder gelöscht, aber das ist nicht beim Teil für Feedback angekommen. Ihr Feedback fehlt vielleicht im Feedback des Projekts. Oder es lässt sich noch geben, nachdem die Kopie geschlossen wurde, oder wird abgewiesen, solange sie offen ist.
refusal-by-comments-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Feedback angekommen. Vielleicht sehen die falschen Leute das Feedback des Projekts, markieren es als erledigt oder löschen es.
refusal-by-comments-remember-standing = Der Teil für Feedback hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Sein Feedback wird vielleicht angezeigt, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-comments-stop-watching-deleted-threads = Ein Kommentar wurde gelöscht, aber manche beobachten ihn noch, obwohl sie nichts mehr dazu erfahren.
refusal-by-comments-stop-watching-of-members-gone = Ein Mitglied hat ein Projekt verlassen oder wurde entfernt, beobachtet aber noch seine Lesekopien.
refusal-by-comments-sweep-deleted-reading-copy = Das Feedback einer gelöschten Lesekopie wurde nicht gelöscht. Sein Text bleibt gespeichert, obwohl es niemand mehr finden kann.
refusal-by-comments-watch-reading-copies-made = Eine Lesekopie wurde erstellt, aber wer sie erstellt hat, beobachtet sie nicht und erfährt nichts vom Feedback dazu.
refusal-by-comments-watch-threads-written-in = Ein Kommentar oder eine Antwort wurde gegeben, aber wer sie gegeben hat, beobachtet den Kommentar nicht und erfährt nichts von den Antworten darauf.
refusal-by-follow-assets-for-appearances = Der Teil für Vorkommen hat nicht von einem hochgeladenen oder gelöschten Bild erfahren. Deshalb wird vielleicht falsch angezeigt, wo es vorkommt.
refusal-by-forget-appearances-of-deleted-project = Die Stellen, an denen die Ideen eines gelöschten Projekts vorkamen, wurden nicht entfernt. Sie sind noch gespeichert.
refusal-by-forget-appearances-of-deleted-idea = Eine gelöschte Idee steht noch dort, wo sie vorkam.
refusal-by-forget-blocks-of-the-gone = Die Blockierungen eines gelöschten Projekts oder Kontos wurden nicht vergessen. Sie stehen noch in der Liste und behalten die ID des Kontos.
refusal-by-forget-notices-of-deleted-account = Die Benachrichtigungen eines gelöschten Kontos wurden nicht gelöscht. Sie und der Name des Kontos bleiben gespeichert, bis die Benachrichtigungen als zu alt gelöscht werden.
refusal-by-forget-notices-of-deleted-comments = Die Benachrichtigungen zu einem gelöschten oder getilgten Kommentar wurden nicht gelöscht. Sie bleiben in der Glocke, bis sie geschlossen oder als zu alt gelöscht werden.
refusal-by-forget-notices-of-ended-guest-invitation = Die Benachrichtigungen zu einem Link, der genutzt, zurückgezogen oder gelöscht wurde, wurden nicht gelöscht. Sie bleiben in der Glocke, bis sie geschlossen oder als zu alt gelöscht werden.
refusal-by-forget-notices-of-ended-invitation = Die Benachrichtigungen zu einer Einladung, die angenommen, zurückgezogen, abgelehnt oder ausgemustert wurde, wurden nicht gelöscht. Sie bleiben, bis sie geschlossen oder als zu alt gelöscht werden.
refusal-by-forget-notices-of-forgotten-guest = Ein Gast bat darum, vergessen zu werden, aber die für ihn gespeicherten Benachrichtigungen wurden nicht gelöscht. Sie werden gelöscht, sobald sie alt sind.
refusal-by-found-members-of-started-project = Wer ein Projekt angelegt hat, wurde nicht als Eigentümer:in eingetragen. Die Person kann das Projekt vielleicht nicht erreichen.
refusal-by-guests-contact-known-project-guests = Eine Adresse wurde eingeladen, aber der bekannte Gast des Projekts mit dieser Adresse wurde nicht als kontaktiert vermerkt. Er wird vielleicht zu früh vergessen.
refusal-by-guests-remember-account-names = Die Registrierung oder Löschung eines Kontos ist nicht beim Teil für Gäste angekommen. Seine Links sagen vielleicht nicht, wer sie teilt, oder nennen noch ein gelöschtes Konto.
refusal-by-guests-remember-mail-blocks = Eine Blockierung, die gesetzt, aufgehoben oder vergessen wurde, ist nicht beim Teil für Gäste angekommen. Eine Adresse, die Mails von der Instanz blockiert, bekommt beim Beitreten vielleicht trotzdem den eigenen Link eines Gastes gemailt. Oder eine Adresse, die sie wieder erlaubt, bekommt ihn nicht.
refusal-by-guests-remember-project-names = Der Name eines Projekts oder seine Löschung ist nicht beim Teil für Gäste angekommen. Was mit einem Konto geteilt ist, zeigt vielleicht keinen oder einen alten Namen des Werks.
refusal-by-guests-remember-reading-copies = Eine Lesekopie wurde erstellt, umbenannt, verlängert oder gelöscht, aber das ist nicht beim Teil für Gäste angekommen. Sie lässt sich vielleicht nicht über Links teilen, oder sie wird unter altem Namen oder nach dem Schließen geteilt. Oder die Links einer gelöschten Kopie bleiben zurück.
refusal-by-guests-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Gäste angekommen. Vielleicht sehen oder ändern die falschen Leute die Links zu den Lesekopien des Projekts.
refusal-by-guests-remember-standing = Der Teil für Gäste hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Seine Lesekopien lassen sich vielleicht über Links teilen, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-guests-rename-known-project-guests = Ein Gast wurde umbenannt, aber nicht unter dem Namen, unter dem sein Projekt ihn kennt. Eigentümer:innen und Autor:innen finden ihn beim erneuten Einladen unter dem früheren Namen.
refusal-by-guests-send-pending-invitations = Leute, die zu einer gerade erstellten Lesekopie eingeladen wurden, wurden nicht eingeladen, als der Teil für Gäste davon erfuhr. Sie bekommen keinen Link und werden nach einer Stunde verworfen.
refusal-by-guests-tell-mentioned-guests = Feedback hat Gäste erwähnt, aber der Teil für Gäste hat es nicht erfahren. Sie bekommen keine Mail dazu.
refusal-by-guests-withdraw-links-of-members-gone = Ein Mitglied hat ein Projekt verlassen oder wurde daraus entfernt, aber der Teil für Gäste hat es nicht erfahren. Die Links, die es zu den Lesekopien geteilt hat, lassen Gäste noch beitreten.
refusal-by-ideas-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Ideen angekommen. Vielleicht können die falschen Leute die Ideen des Projekts sehen, festhalten oder ändern.
refusal-by-ideas-remember-standing = Der Teil für Ideen hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Seine Ideen lassen sich vielleicht zeigen oder ändern, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-index-attachments = Eine Änderung an einer Gliederung wurde nicht in der Liste vermerkt, was jede Gliederung enthält.
refusal-by-index-outline-appearances = Wo eine Idee in der Gliederung vorkommt, wurde nicht aktualisiert.
refusal-by-index-pinned-ideas = Eine Idee wurde an eine Pinnwand angepinnt oder von ihr gelöst, aber das wurde nicht in der Liste vermerkt, welche Ideen jede Pinnwand enthält.
refusal-by-index-scene-appearances = Wo eine Idee oder ein Bild in deinen Szenen vorkommt, wurde nicht aktualisiert.
refusal-by-invitations-forget-deleted-account = Der Teil für Einladungen speichert noch Namen und Adresse eines gelöschten Kontos.
refusal-by-invitations-remember-blocks = Eine Blockierung, die gesetzt, aufgehoben oder vergessen wurde, ist nicht beim Teil für Einladungen angekommen. Ein Konto sieht vielleicht eine Einladung von einem Projekt, das es blockiert hat. Oder es sieht keine von einem Projekt, das es wieder erlaubt.
refusal-by-invitations-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Einladungen angekommen. Vielleicht können die falschen Leute andere in das Projekt einladen oder seine Einladungen sehen.
refusal-by-invitations-remember-standing = Der Teil für Einladungen hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Vielleicht lassen sich Leute in das Projekt einladen, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-invitations-remember-who-signed-up = Der Teil für Einladungen hat nichts von einer neuen Registrierung erfahren. Einladungen an die Adresse dieser Person oder von ihr können nicht zeigen, wem sie gehören.
refusal-by-join-by-accepted-invitation = Jemand hat eine Einladung in ein Projekt angenommen, wurde aber nicht hinzugefügt. Die Person kann das Projekt nicht erreichen.
refusal-by-keep-invitation-tickets = Eine neue oder geänderte Einladung ist nicht beim Teil für Konten angekommen. Mit ihrem Link kann sich die eingeladene Adresse vielleicht nicht registrieren. Oder der Link funktioniert noch, nachdem die Einladung zurückgezogen oder abgelehnt wurde.
refusal-by-keep-word-counts = Die Wortzahl einer Szene wurde nicht aktualisiert.
refusal-by-let-go-of-deleted-account = Ein gelöschtes Konto wurde nicht aus seinen Projekten entfernt. Es steht noch als Mitglied in der Liste, vielleicht sogar als letztes Konto, dem ein Projekt gehört. Sein Name und seine Adresse sind noch gespeichert.
refusal-by-let-go-of-deleted-idea-everywhere = Eine gelöschte Idee ließ sich nicht von einer Pinnwand nehmen.
refusal-by-let-go-of-gone-ideas = Eine gelöschte Idee ließ sich nicht von einer Pinnwand nehmen.
refusal-by-list-the-trash = Die Liste des Papierkorbs hat nicht erfahren, dass eine Idee, eine Szene oder ein Kommentar gelöscht, wiederhergestellt oder endgültig gelöscht wurde. Der Papierkorb eines Projekts zeigt vielleicht das Falsche.
refusal-by-mail-notice = Eine Benachrichtigung, die per Mail kommt, wurde weder gemailt noch als nicht gemailt vermerkt.
refusal-by-members-remember-trashed-projects = Der Teil für Mitglieder hat nicht erfahren, dass ein Projekt in den Papierkorb verschoben oder wiederhergestellt wurde. Deshalb stimmen vielleicht die Regeln nicht, wer das Projekt lesen und ändern darf.
refusal-by-note-comments-given = Zu einer Lesekopie wurde Feedback gegeben, aber wer sie beobachtet, hat keine Benachrichtigung dazu bekommen.
refusal-by-note-guest-mentioned = Ein Gast wurde in einem Kommentar erwähnt, hat aber keine Mail dazu bekommen.
refusal-by-note-invited = Eine Einladung wurde verschickt, aber ihre Adresse hat keine Benachrichtigung dazu bekommen.
refusal-by-note-mentioned = Jemand wurde in einem Kommentar erwähnt, hat aber keine Benachrichtigung dazu bekommen.
refusal-by-note-role-changed = Die Rolle einer Person in einem Projekt wurde geändert, aber sie hat keine Benachrichtigung dazu bekommen.
refusal-by-note-shared-with-you = Etwas wurde über seine Adresse mit einem Konto geteilt, aber das Konto hat keine Benachrichtigung dazu bekommen.
refusal-by-notifications-remember-blocks = Eine Blockierung, die gesetzt, aufgehoben oder vergessen wurde, ist nicht beim Teil für Benachrichtigungen angekommen. Vielleicht wird jemand von einem Projekt eingeladen, das er blockiert hat. Oder er erfährt nichts von einem, das er wieder erlaubt.
refusal-by-notifications-remember-languages = Der Teil für Benachrichtigungen hat nicht erfahren, welche Sprache ein Konto spricht. Seine Mails gehen vielleicht in einer anderen Sprache hinaus.
refusal-by-notifications-remember-project-names = Der neue Name eines Projekts oder seine Löschung ist nicht beim Teil für Benachrichtigungen angekommen. Eine Benachrichtigung zeigt vielleicht den falschen Projektnamen oder bleibt nach dem Löschen des Projekts in der Liste.
refusal-by-notifications-remember-who-signed-up = Der Teil für Benachrichtigungen hat nichts von einer neuen Registrierung erfahren. Eine Benachrichtigung kann den Namen dieser Person nicht zeigen.
refusal-by-outline-remember-deleted-projects = Der Teil für Gliederungen hat nicht erfahren, dass ein Projekt gelöscht wurde. Deshalb lässt sich vielleicht noch eine Gliederung für dieses Projekt öffnen.
refusal-by-outline-remember-projects-of-ideas = Der Teil für Gliederungen hat nicht erfahren, zu welchem Projekt eine neue Idee gehört. Deshalb könnte eine Gliederung eines anderen Projekts sie aufnehmen.
refusal-by-outline-remember-projects-of-scenes = Der Teil für Gliederungen hat nicht erfahren, zu welchem Projekt eine neue Szene gehört. Deshalb könnte eine Gliederung eines anderen Projekts sie aufnehmen.
refusal-by-outline-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Gliederungen angekommen. Vielleicht können die falschen Leute die Gliederung des Projekts lesen oder ändern.
refusal-by-outline-remember-standing = Der Teil für Gliederungen hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Seine Gliederung wird vielleicht angezeigt, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-projects-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Projekte angekommen. Vielleicht können die falschen Leute das Projekt sehen, ändern, in den Papierkorb verschieben oder wiederherstellen.
refusal-by-projects-remember-standing = Der Teil für Projekte hat nicht angepasst, wer in einem Projekt was darf, nachdem es angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Das Projekt lässt sich vielleicht lesen oder ändern, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-readings-keep-work-languages = Die Angaben eines Projekts sind nicht beim Teil für das Lesen angekommen. Das Werk und ab jetzt erstellte Kopien tragen vielleicht noch die alte Sprache des Werks.
refusal-by-readings-keep-work-titles = Der Name eines Projekts oder seine Löschung ist nicht beim Teil für das Lesen angekommen. Das Werk zeigt vielleicht den alten Namen des Projekts oder bleibt nach dem Löschen des Projekts bestehen.
refusal-by-readings-keep-outlines = Die Gliederung eines Werks ist nicht beim Teil für das Lesen angekommen. Das Werk zeigt seine Abschnitte vielleicht noch wie vorher.
refusal-by-readings-keep-scene-texts = Der Text einer Szene ist nicht beim Teil für das Lesen angekommen. Das Werk zeigt ihn vielleicht noch wie vorher.
refusal-by-readings-let-guests-read = Ein Gast, der beigetreten ist, ist nicht beim Teil für das Lesen angekommen. Er kann die Lesekopie nicht lesen, der er beigetreten ist.
refusal-by-readings-remember-account-names = Die Registrierung oder Löschung eines Kontos ist nicht beim Teil für das Lesen angekommen. Seine Lesekopien nennen vielleicht niemanden, der sie erstellt hat, oder noch ein gelöschtes Konto.
refusal-by-readings-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für das Lesen angekommen. Vielleicht sehen die falschen Leute das Werk des Projekts.
refusal-by-readings-remember-standing = Der Teil für das Lesen hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Sein Werk wird vielleicht angezeigt, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-readings-forget-makers-of-deleted-accounts = Der Teil für das Lesen hat nicht erfahren, dass ein Konto gelöscht wurde. Seine Lesekopien nennen es weiter als ihren Ersteller.
refusal-by-readings-sweep-copies-of-deleted-project = Der Teil für das Lesen hat nicht erfahren, dass ein Projekt gelöscht wurde. Jede seiner Lesekopien bleibt bis zu ihrem Löschtag gespeichert, oder für immer.
refusal-by-remember-pictures = Der Teil für Mitglieder hat nicht erfahren, dass ein Konto sein Bild geändert oder entfernt hat. Mitgliederlisten zeigen für dieses Konto das alte Bild oder den Anfangsbuchstaben.
refusal-by-remember-project-members = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Konten angekommen. Vielleicht wird ein Konto gelöscht, obwohl ihm als letztem ein Projekt gehört, in dem noch andere sind. Oder ein Konto lässt sich nicht löschen, obwohl ihm kein solches Projekt gehört.
refusal-by-remember-project-names = Der neue Name eines Projekts oder seine Löschung ist nicht beim Teil für Einladungen angekommen. Eine Einladung in dieses Projekt zeigt vielleicht den falschen Namen.
refusal-by-remember-project-of-idea = Der Teil für Vorkommen hat nicht erfahren, zu welchem Projekt eine neue Idee gehört. Deshalb wird nicht angezeigt, wo diese Idee vorkommt.
refusal-by-remember-who-is-leaving = Der Teil für Mitglieder hat nicht erfahren, dass ein Konto um seine Löschung gebeten oder sie zurückgenommen hat. Die Rollen des Kontos lassen sich vielleicht noch ändern, obwohl sie eingefroren sein sollten. Oder sie bleiben eingefroren, obwohl sie es nicht sein sollten.
refusal-by-remember-who-signed-up = Der Teil für Mitglieder hat den Namen einer Person nicht erfahren, die sich registriert hat. Die Projekte, denen sie beitritt, zeigen sie ohne Namen.
refusal-by-restyle-quotation-marks-of-project = Die Anführungszeichen eines Werks wurden nicht alle in seinem neuen Stil gesetzt.
refusal-by-scenes-remember-projects-of-ideas = Der Teil für Szenen hat nicht erfahren, zu welchem Projekt eine neue Idee gehört. Deshalb könnte eine Szene eines anderen Projekts diese Idee verknüpfen.
refusal-by-scenes-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Szenen angekommen. Vielleicht können die falschen Leute die Szenen des Projekts lesen, schreiben oder gemeinsam live bearbeiten.
refusal-by-scenes-remember-standing = Der Teil für Szenen hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Seine Szenen werden vielleicht angezeigt, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-statistics-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für Statistik angekommen. Vielleicht sehen die falschen Leute die Wortzahlen des Projekts.
refusal-by-statistics-remember-standing = Der Teil für Statistik hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Seine Wortzahlen werden vielleicht angezeigt, während es im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-tell-outline-state = Eine Änderung an einer Gliederung wurde den anderen Teilen nicht mitgeteilt.
refusal-by-trash-remember-roles = Eine Änderung an den Mitgliedern eines Projekts ist nicht beim Teil für den Papierkorb angekommen. Vielleicht sehen die falschen Leute den Papierkorb des Projekts.
refusal-by-trash-remember-standing = Der Teil für den Papierkorb hat nicht erfahren, dass ein Projekt angelegt, in den Papierkorb verschoben, wiederhergestellt oder gelöscht wurde. Sein Papierkorb wird vielleicht angezeigt, während das Projekt im Papierkorb liegt, oder nach dem Wiederherstellen nicht.
refusal-by-unlink-deleted-idea = Die Verknüpfung einer gelöschten Idee mit ihren Szenen ließ sich nicht lösen.
refusal-by-unpin-deleted-idea = Eine gelöschte Idee ließ sich nicht von einer Pinnwand nehmen.
refusal-by-withdraw-invitation-if-project-gone = Eine Einladung wurde nicht zurückgezogen, obwohl ihr Projekt inzwischen gelöscht wurde. Ihr Link lässt sich vielleicht noch zum Annehmen nutzen.
refusal-by-withdraw-invitations-of-deleted-project = Die offenen Einladungen in ein gelöschtes Projekt wurden nicht zurückgezogen. Ihre Links lassen sich vielleicht noch zum Annehmen nutzen.
missing = An dieser Adresse ist nichts gewoben.
not-found-hint = Vielleicht wurde es gelöscht, oder die Adresse stimmt nicht.
not-found-to-projects = Zu deinen Projekten

moment =
    { $day }. { $month ->
        [1] Jan.
        [2] Feb.
        [3] März
        [4] Apr.
        [5] Mai
        [6] Juni
        [7] Juli
        [8] Aug.
        [9] Sept.
        [10] Okt.
        [11] Nov.
       *[12] Dez.
    } { $year }, { $hour }:{ $minute }

day =
    { $day }. { $month ->
        [1] Jan.
        [2] Feb.
        [3] März
        [4] Apr.
        [5] Mai
        [6] Juni
        [7] Juli
        [8] Aug.
        [9] Sept.
        [10] Okt.
        [11] Nov.
       *[12] Dez.
    } { $year }

deletion-pending-heading = Dein Konto wird gelöscht
deletion-pending-asked = Du hast die Löschung deines Kontos am { $asked } veranlasst. Am { $until } werden dein Konto und die Projekte, in denen nur du Mitglied bist, endgültig gelöscht.
deletion-pending-nothing-lost = Bis dahin geht nichts verloren. Behältst du dein Konto, bleibst du angemeldet und findest jedes Projekt so vor, wie du es verlassen hast.
deletion-pending-keep = Mein Konto behalten
deletion-pending-let-go = Abmelden und löschen lassen
deletion-pending-by-the-operator = Wer diese Weaveling-Instanz verwaltet, hat die Löschung deines Kontos für den { $until } geplant. Frag nach, wenn du es behalten willst.
deletion-pending-sign-out = Abmelden
your-account-heading = Dein Konto
your-account-delete-heading = Dieses Konto löschen
your-account-delete-hint = Dein Konto und alles, was dazugehört, werden nach 30 Tagen endgültig gelöscht.
your-account-delete = Dieses Konto löschen …
your-account-delete-question = Dein Konto löschen?
your-account-delete-kept = Du wirst sofort überall abgemeldet. Dein Konto und deine Arbeit bleiben 30 Tage erhalten, bis zum { $until }. Melde dich vorher an, um alles zu behalten. Danach ist es endgültig weg.
your-account-delete-alone = Projekte, in denen nur du Mitglied bist, werden ebenfalls gelöscht.
your-account-delete-comments = Meine Kommentare löschen
your-account-delete-comments-hint = Sonst bleiben sie bei den Autorinnen und Autoren, ohne deinen Namen. Gelöschte erscheinen als „Kommentar gelöscht“, und Antworten anderer bleiben.
your-account-delete-password = Dein Passwort, damit wir sicher sind, dass du es bist
your-account-keep = Mein Konto behalten
your-account-delete-confirm = Mein Konto löschen
your-account-hand-over-heading = Übergib diese Projekte zuerst
your-account-hand-over-hint = Dir allein gehören Projekte, in denen auch andere Mitglied sind. Lass jedes davon noch jemand anderem gehören oder lösche es. Dann kannst du dein Konto löschen.
your-account-hand-over-members = Mitglieder
your-account-hand-over-close = Schließen

sign-in-heading = Anmelden
sign-in-email = E-Mail-Adresse
sign-in-password = Passwort
sign-in-confirm = Anmelden
passkey-sign-in = Mit Passkey anmelden
passkey-or-password = oder mit deinem Passwort
passkey-not-touched = Es wurde kein Passkey verwendet. Versuche es noch einmal oder melde dich mit deinem Passwort an.
passkey-failed = Dein Browser konnte nicht nach einem Passkey fragen. Melde dich mit deinem Passwort an.
sign-out = Abmelden
refused-email-malformed = Das ist keine E-Mail-Adresse wie name@example.com.
refused-email-too-long = Eine E-Mail-Adresse darf höchstens { $max } Zeichen lang sein, diese hat { $actual }.
refused-account-name-blank = Ein Konto braucht einen Namen.
refused-account-name-control-character = Ein Name darf keine Steuerzeichen enthalten.
refused-account-name-too-long = Ein Name darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-password-too-short = Ein Passwort braucht mindestens { $min } Zeichen, dieses hat { $actual }.
refused-password-too-long = Ein Passwort darf höchstens { $max } Zeichen lang sein, dieses hat { $actual }.
refused-verification-code-wrong = Dieser Code ist falsch oder nicht mehr gültig. Fordere bei Bedarf einen neuen an.
refused-sign-in-refused = Die E-Mail-Adresse oder das Passwort ist falsch.
refused-address-not-verified = Diese E-Mail-Adresse ist noch nicht bestätigt. Gib den Code ein, den wir dorthin geschickt haben.
refused-not-signed-in = Bitte melde dich zuerst an.
sign-up-heading = Registrieren
sign-up-name = Dein Name
sign-up-password-hint = Mindestens 12 Zeichen.
sign-up-confirm = Registrieren
sign-up-instead = Noch kein Konto? Registrieren
sign-in-instead = Schon ein Konto? Anmelden
set-up-heading = Diese Weaveling-Instanz einrichten
set-up-hint = Diese Weaveling-Instanz wird noch von niemandem verwaltet. Registriere dich mit dem Code aus dem Server-Log. Sobald deine Adresse bestätigt ist, verwaltest du sie.
set-up-code = Code aus dem Server-Log
invitation-accept-heading = Du bist eingeladen
invitation-accept-hint = Wähle deinen Namen und ein Passwort. Dein Konto nutzt die E-Mail-Adresse, an die die Einladung ging.
invitation-signed-in = Du bist als { $email } angemeldet. Nimm die Einladung an, um dem Projekt beizutreten.
invitation-accept = Annehmen
invitation-accepted = Einladung angenommen. Das Projekt erscheint gleich in deiner Liste.
invitation-decline = Ablehnen
invitation-declined = Du hast die Einladung abgelehnt.
invitation-decline-instead = Einladung stattdessen ablehnen
invitation-declined-heading = Einladung abgelehnt
invitation-declined-hint = Du hast sie abgelehnt. Die Person, die dich eingeladen hat, sieht das, und der Link funktioniert nicht mehr.
notifications = Benachrichtigungen
notifications-waiting = Benachrichtigungen: { $count } neu
notifications-none = Gerade gibt es nichts Neues.
notifications-more = { $count } weitere warten. Schließe welche, um sie zu sehen.
ago-just-now = gerade eben
ago-minutes = vor { $minutes } Min.
ago-hours = vor { $hours } Std.
notice-invitation-by = { $by } lädt dich als { $role ->
        [owner] Eigentümer:in
        [author] Autor:in
       *[reader] Leser:in
    } in { $project } ein.
notice-invitation = Du bist als { $role ->
        [owner] Eigentümer:in
        [author] Autor:in
       *[reader] Leser:in
    } in { $project } eingeladen.
notice-invitation-until = Offen bis { $day }
notice-mentioned-open = Kommentar ansehen
notice-shared-read = Leseexemplar lesen
notice-comments-given-by = { $by } hat { $given } zu einer Lesekopie von { $project } hinterlassen.
notice-comments-given = Jemand hat { $given } zu einer Lesekopie von { $project } hinterlassen.
notice-comments-given-comments = { $count ->
        [one] 1 Kommentar
       *[other] { $count } Kommentare
    }
notice-comments-open = Feedback anzeigen
notice-replied-by = { $by } hat auf einen Kommentar in { $project } geantwortet.
notice-replied = Jemand hat auf einen Kommentar in { $project } geantwortet.
notice-replied-open = Unterhaltung anzeigen
notice-not-delivered-open-copy = Zum Leseexemplar
notice-not-delivered-open-invitations = Zu den Einladungen
notification-settings-heading = Benachrichtigungseinstellungen
notification-settings-lead = Wähle, wie du von jeder Art Benachrichtigung erfährst.
notification-settings-kinds = Worüber du benachrichtigt wirst
notification-settings-mail-to = Mails gehen an { $email }, die Adresse, mit der du dich anmeldest.
notification-settings-mentioned = Jemand erwähnt dich
notification-settings-mentioned-hint = In einem Kommentar oder einer Antwort
notification-settings-comments = Feedback zu etwas, das du beobachtest
notification-settings-comments-hint = Kommentare für die Mitglieder und für die Lesenden. Was du erstellst, beobachtest du automatisch.
notification-settings-replied = Antworten auf etwas, das du beobachtest
notification-settings-replied-hint = Auf deine Kommentare, und wo du geantwortet hast
notification-settings-shared = Etwas wird mit dir geteilt
notification-settings-shared-hint = Ein Leseexemplar, über einen Link für deine Adresse
notification-settings-invited = Du wirst zu einem Projekt eingeladen
notification-settings-invited-hint = Sie wartet immer in deiner Glocke auf deine Antwort
notification-settings-role = Deine Rolle ändert sich
notification-settings-role-hint = In einem Projekt, zu dem du gehörst
notification-settings-saved = Gespeichert.
blocked-heading = Blockiert
blocked-lead = Was dich nicht erreichen darf, und wie du es wieder erlaubst.
blocked-projects = Projekte, die dich nicht einladen dürfen
blocked-projects-none = Noch keine. Du kannst ein Projekt blockieren, wenn du seine Einladung ablehnst.
blocked-projects-hint = Darf dich weder einladen noch etwas mit dir teilen
blocked-projects-allow = Wieder erlauben
blocked-projects-allowed = Das Projekt darf dich wieder einladen.
blocked-mail = Mails von dieser Instanz
blocked-mail-stopped = Keine Mails von { $instance }
blocked-mail-hint = Niemand hier kann dir eine Mail schicken lassen. Mails, die du selbst anforderst, kommen trotzdem.
blocked-mail-allow = Wieder Mails schicken
blocked-mail-allowed = Du bekommst wieder Mails von dieser Weaveling-Instanz.
blocked-address-title = Ein Projekt darf dich wieder einladen
blocked-address-hint = Hast du ein Projekt über eine Mail von ihm gebeten, dich nicht mehr einzuladen? Gib die Adresse an, an die es geschrieben hat, und wir schicken ihr einen Link zu dem, was sie blockiert.
blocked-address-email = Deine Adresse
blocked-address-ask = Schick mir einen Link
blocked-address-account = Hast du ein Konto mit dieser Adresse? Seine Blockierungen findest du unter Dein Konto › Blockiert.
blocked-address-sign-in = Anmelden
blocked-address-mailed-title = Schau in dein Postfach
blocked-address-mailed = Wir haben einen Link an { $address } geschickt. Er öffnet, was diese Adresse hier blockiert, und gilt einen Tag lang.
blocked-address-mailed-nothing = Nach ein paar Minuten noch nichts da? Schau im Spam nach und frag dann noch einmal.
blocked-address-mail-again = Noch einmal schicken
blocked-address-another = Andere Adresse
blocked-address-listed-title = Was deine Adresse blockiert
blocked-address-listed-lead = Was die Adresse, an die dieser Link ging, nicht erreichen darf, und wie du es wieder erlaubst.
blocked-address-projects-none = Keine. Ein Projekt wird über den Link in einer Mail von ihm blockiert, wenn du darum bittest, vergessen zu werden.
blocked-address-nowhere-title = Dieser Link funktioniert nicht mehr
blocked-address-nowhere = Ein Link zu dem, was deine Adresse blockiert, gilt einen Tag lang und nur vollständig. Fordere einen neuen an oder kopiere ihn noch einmal aus der Mail.
blocked-address-ask-anew = Neuen Link anfordern
notification-way-bell = Glocke
notification-way-mail = Mail
notification-way-both = Glocke und Mail
notification-way-nothing = Gar nicht
notice-invitation-unnamed-project = ein Projekt
notice-invitation-join = Beitreten
notice-invitation-decline = Ablehnen
notice-invitation-decline-asked = Die Einladung ablehnen?
notice-block-project = Mich nicht wieder in dieses Projekt einladen
notice-back = Zurück
notice-block-offer = Nicht mehr einladen…
notice-block-asked = Soll dich dieses Projekt nicht wieder einladen? Die Benachrichtigung wird dabei geschlossen.
notice-block-confirm = Nicht mehr einladen
notice-invitation-joined = Du bist { $project } beigetreten. Es erscheint gleich in deiner Liste.
notice-invitation-declined = Du hast die Einladung zu { $project } abgelehnt.
notice-not-delivered-shared-copy = einem Leseexemplar
notice-not-delivered-shared = Die Einladung für { $to } zu { $copy } von { $project } konnte nicht zugestellt werden. Gib ihren Link selbst weiter.
notice-not-delivered-invitations = den Einladungen
notice-not-delivered-invited-project = Die Einladung für { $to } zu { $project } konnte nicht zugestellt werden. Zieh sie bei { $invitations } zurück und lade später erneut ein.
notice-not-delivered-invited-instance = Die Einladung für { $to } zu dieser Weaveling-Instanz konnte nicht zugestellt werden. Zieh sie bei { $invitations } zurück und lade später erneut ein.
notice-shared-copy = ein Leseexemplar
notice-shared-by = { $by } teilt { $copy } von { $project } mit dir.
notice-shared = Jemand teilt { $copy } von { $project } mit dir.
notice-mentioned-comment = in einem Kommentar
notice-mentioned-by = { $by } hat dich { $comment } in { $project } erwähnt.
notice-mentioned = Du wurdest { $comment } in { $project } erwähnt.
notice-unnamed-project = einem Projekt
notice-role-changed-by = { $by } hat deine Rolle in { $project } zu { $role ->
        [owner] Eigentümer:in
        [author] Autor:in
       *[reader] Leser:in
    } geändert.
notice-role-changed = Deine Rolle in { $project } ist jetzt { $role ->
        [owner] Eigentümer:in
        [author] Autor:in
       *[reader] Leser:in
    }.
code-heading = Bestätige deine Adresse
code-sent = Wir haben einen Code an { $email } geschickt.
code-field = Code
code-confirm = Bestätigen
code-again = Neuen Code schicken
code-sent-again = Ein neuer Code ist unterwegs.
code-confirmed = Deine Adresse ist bestätigt. Du kannst dich jetzt anmelden.
code-enter = Code eingeben
unreachable-heading = Der Server ist nicht erreichbar
try-again = Noch einmal versuchen
account-menu = Konto: { $name }
reset-instead = Passwort vergessen?
reset-heading = Neues Passwort festlegen
reset-ask = Code schicken
reset-password = Neues Passwort
reset-confirm = Neues Passwort festlegen
reset-done = Dein neues Passwort ist gesetzt. Du kannst dich jetzt damit anmelden.
back-to-sign-in = Zurück zur Anmeldung
refused-too-many-tries =
    { $minutes ->
        [one] Zu viele Versuche. Bitte warte eine Minute, bevor du es noch einmal versuchst.
       *[other] Zu viele Versuche. Bitte warte { $minutes } Minuten, bevor du es noch einmal versuchst.
    }
refused-limit-reached = Hier ist kein Platz für mehr. Es passen höchstens { $most }.
refused-too-often =
    { $minutes ->
        [one] Das hast du gerade sehr oft gemacht. Bitte warte eine Minute.
       *[other] Das hast du gerade sehr oft gemacht. Bitte warte { $minutes } Minuten.
    }
refused-operator-code-wrong = Das ist nicht der Code, den der Server ins Log geschrieben hat.
account-menu-operator = Instanz verwalten
path-account = Dein Konto
path-person = Person
person-not-there-heading = Niemand zu sehen
person-not-there = Diese Person gibt es nicht, oder ihr teilt kein Projekt.
person-more-later = Mehr über die Menschen, mit denen du schreibst, folgt hier.
security-heading = Sicherheit
security-hint = Wie du dich bei dieser Weaveling-Instanz anmeldest.
security-second-step = Zweiter Schritt
security-second-step-hint = Nach deinem Passwort kann Weaveling nach einem zweiten Schritt fragen, sodass ein Passwort allein nicht zur Anmeldung reicht.
security-second-step-on = Aktiv seit { $when }
security-second-step-off = Aus
security-ways = Anmeldemethoden
security-ways-none = Bisher nur dein Passwort.
security-mark-alone = meldet allein an
security-mark-second-step = zweiter Schritt
security-app = Authenticator-App
security-app-on-since = An seit { $when }
security-app-actions = Aktionen für die Authenticator-App
security-codes = Wiederherstellungscodes
security-codes-left = { $left } von 10 übrig
security-set-up-app = Authenticator-App einrichten
security-password = Dein Passwort, um sicherzugehen, dass du es bist
security-key-named = Sicherheitsschlüssel „{ $name }“
security-key-added = Hinzugefügt { $when }
security-key-actions = Aktionen für { $name }
security-add-key = Sicherheitsschlüssel hinzufügen
key-name = Name
key-name-example = YubiKey blau
key-made-heading = Dein Schlüssel ist erstellt
key-made-hint = Dein Browser hat ihn registriert. Gib ihm einen Namen, an dem du ihn wiedererkennst. Du nutzt ihn als zweiten Schritt nach deinem Passwort.
key-made-dismiss = Nicht hinzufügen
key-made-done = Schlüssel hinzufügen
key-added = Der Schlüssel ist hinzugefügt. Überall sonst wurdest du abgemeldet.
key-added-with-codes = Der Schlüssel ist hinzugefügt, und die Anmeldung fragt jetzt nach einem zweiten Schritt. Überall sonst wurdest du abgemeldet.
key-not-made = Es wurde kein Schlüssel erstellt.
key-held-here = Dieser Schlüssel gehört schon zu deinem Konto.
key-failed = Dein Browser konnte keinen Schlüssel erstellen. Versuche einen anderen Browser oder Schlüssel.
key-rename = Umbenennen
key-rename-heading = „{ $name }“ umbenennen
key-rename-confirm = Speichern
key-remove = Entfernen
key-remove-heading = „{ $name }“ entfernen?
key-remove-hint = Du kannst dich nicht mehr mit diesem Schlüssel anmelden, und überall sonst wirst du abgemeldet.
key-remove-confirm = Entfernen
key-removed = Der Schlüssel ist entfernt. Überall sonst wurdest du abgemeldet.
security-passkey-named = Passkey „{ $name }“
security-add-passkey = Passkey hinzufügen
security-new-passkey = Passkey
security-new-key = Sicherheitsschlüssel
security-welcome = Dein Konto ist bereit. Ein Passkey oder ein zweiter Schritt lässt sich jetzt hinzufügen oder später jederzeit auf dieser Seite.
security-welcome-later = Nicht jetzt, zu meinen Projekten
key-promote = Als Passkey nutzen
key-promote-heading = „{ $name }“ zum Passkey machen
key-promote-hint = Der Schlüssel wird neu als Passkey eingerichtet, damit er allein zur Anmeldung reicht. Dein Browser bittet dich, ihn zu berühren, und um seine PIN oder deinen Fingerabdruck. Danach ersetzt er den Schlüssel, wie er jetzt ist. War er dein einziger zweiter Schritt, wird bei der Anmeldung keiner mehr abgefragt, deine Wiederherstellungscodes funktionieren nicht mehr, und überall sonst wirst du abgemeldet.
key-promote-confirm = Zum Passkey machen
key-promoted = Der Schlüssel ist jetzt ein Passkey und reicht allein zur Anmeldung.
key-demote = Als zweiten Schritt nutzen
key-demote-heading = „{ $name }“ als zweiten Schritt nutzen
key-demote-hint = Der Passkey reicht nicht mehr allein zur Anmeldung. Bei der Anmeldung wirst du zuerst nach deinem Passwort gefragt, dann nach dem Schlüssel. Überall sonst wirst du abgemeldet.
key-demote-confirm = Als zweiten Schritt nutzen
key-demoted = Der Passkey ist jetzt dein zweiter Schritt.
key-demoted-with-codes = Der Passkey ist jetzt dein zweiter Schritt, und bei der Anmeldung wirst du erst nach deinem Passwort, dann nach ihm gefragt. Überall sonst wurdest du abgemeldet.
two-step-unavailable = Diese Weaveling-Instanz unterstützt die Anmeldung in zwei Schritten noch nicht. Bitte den Betreiber, sie einzurichten.
two-step-set-up-anew = Neu einrichten
two-step-set-up-heading = Anmeldung in zwei Schritten einrichten
two-step-set-up-hint = Nach deinem Passwort fragt Weaveling künftig nach einem Code aus einer App auf deinem Telefon.
two-step-scan = 1 · Scanne dies mit deiner Authenticator-App
two-step-qr = QR-Code für deine Authenticator-App
two-step-cannot-scan = Scannen geht nicht? Tippe diesen Schlüssel ein:
two-step-copy-key = Schlüssel kopieren
two-step-code = 2 · Gib den Code ein, den deine App zeigt
two-step-cancel = Abbrechen
two-step-confirm = Bestätigen
two-step-nothing-yet = Es ändert sich nichts, bis dieser Code bestätigt ist.
two-step-on-now = Die Anmeldung in zwei Schritten ist an. Überall sonst wurdest du abgemeldet.
two-step-codes-heading = Bewahre diese Wiederherstellungscodes auf
two-step-codes-hint = Verlierst du dein Telefon, kannst du jeden Code einmal statt des Codes aus der App nutzen. Sie werden nur jetzt angezeigt.
two-step-codes-download = Als Text herunterladen
two-step-codes-copy = Kopieren
two-step-codes-print = Drucken
two-step-codes-kept = Ich habe sie sicher aufbewahrt
two-step-done = Fertig
copy-done = Kopiert
copy-refused = Kopieren ging nicht
second-step-code = Der Code, den deine App für Weaveling zeigt
second-step-confirm = Bestätigen
second-step-key-touch = Berühre deinen Sicherheitsschlüssel.
second-step-key-use = Schlüssel verwenden
second-step-key-not-touched = Es wurde kein Schlüssel berührt. Versuche es noch einmal oder nimm einen anderen Weg.
second-step-key-failed = Dein Browser konnte nicht nach dem Schlüssel fragen. Nimm einen anderen Weg.
second-step-another-way = Einen anderen Weg nutzen
second-step-first-from-now-on = Diesen Weg ab jetzt zuerst nutzen
another-way-heading = Ein anderer Weg
another-way-hint = Wähle, wie du diesmal bestätigst, dass du es bist.
another-way-key = Sicherheitsschlüssel
another-way-key-hint = Berühre deinen Schlüssel
another-way-app = Authenticator-App
another-way-app-hint = Gib den Code ein, den sie zeigt
another-way-recovery = Wiederherstellungscode
another-way-recovery-hint = Jeder Code funktioniert einmal
another-way-asked-first = Wird gerade zuerst abgefragt
security-preferred-way = Zuerst abfragen
security-preferred-key = Einen Sicherheitsschlüssel
security-preferred-key-hint = Den Schlüssel berühren
security-preferred-app = Die Authenticator-App
security-preferred-app-hint = Den Code eingeben, den sie zeigt
security-preferred-last-used = Den, den ich zuletzt genutzt habe
security-preferred-last-used-hint = Der Weg, den du zuletzt genutzt hast, auf jedem Gerät
second-step-recovery-code = Einer deiner Wiederherstellungscodes
second-step-recovery-hint = Jeder Code funktioniert einmal. Groß oder klein, mit oder ohne Bindestrich.
second-step-no-codes = Keine Codes mehr und kein Telefon? Der Betreiber dieser Weaveling-Instanz kann die Anmeldung in zwei Schritten für dich ausschalten.
second-step-not-you = nicht du?
second-step-ran-out = Die Anmeldung hat zu lange gedauert. Bitte melde dich noch einmal an.
recovery-note = Du hast dich mit einem Wiederherstellungscode angemeldet; { $left } sind übrig. Telefon verloren?
recovery-note-last = Das war dein letzter Wiederherstellungscode. Erstelle neue oder richte die Anmeldung in zwei Schritten neu ein, bevor du dich abmeldest.
recovery-note-set-up-anew = Anmeldung in zwei Schritten neu einrichten
two-step-draw-codes = Neue Codes erstellen
two-step-draw-codes-hint = Die neuen Codes ersetzen die alten, die danach nicht mehr funktionieren.
two-step-codes-drawn = Neue Wiederherstellungscodes wurden erstellt. Die alten funktionieren nicht mehr.
two-step-turn-off = Ausschalten
two-step-turn-off-hint = Bei der Anmeldung wird nicht mehr nach einem Code aus deiner App gefragt, und überall sonst wirst du abgemeldet. Ist kein Schlüssel als zweiter Schritt eingerichtet, funktionieren auch deine Wiederherstellungscodes nicht mehr.
two-step-set-up-password-hint = Gib zuerst dein Passwort ein. Dann siehst du den Code, den du in deiner App hinzufügst. Richtest du sie neu ein, ersetzt das die App, die du jetzt nutzt, und deine Wiederherstellungscodes.
security-add-passkey-hint = Gib zuerst dein Passwort ein. Dann fragt dein Browser nach dem Passkey.
security-add-key-hint = Gib zuerst dein Passwort ein. Dann fragt dein Browser nach dem Schlüssel.
security-password-go-on = Weiter
two-step-turned-off = Die Anmeldung in zwei Schritten ist aus. Überall sonst wurdest du abgemeldet.
instance-account-two-step = Anmeldung in zwei Schritten
instance-account-ways-in = Anmeldemethoden
instance-account-actions = Aktionen für { $name }
instance-ways-dialog = Wie sich { $name } anmeldet
instance-ways-password = Passwort
instance-ways-password-hint = Bei der Registrierung gesetzt, durch Zurücksetzen des Passworts geändert
instance-ways-always-kept = lässt sich nicht entfernen
instance-ways-signs-in-alone = reicht allein zur Anmeldung
instance-ways-second-step = zweiter Schritt
instance-ways-remove = Entfernen
instance-ways-remove-named = { $name } entfernen
instance-ways-turn-off = Ausschalten
instance-ways-turn-off-app = App ausschalten
instance-ways-removing = „{ $name }“ entfernen
instance-ways-turning-off = Authenticator-App ausschalten
instance-ways-still-password = { $name } meldet sich weiter mit dem Passwort an und wird überall abgemeldet.
instance-ways-still-second-step = { $name } meldet sich weiter mit dem Passwort und einem zweiten Schritt an und wird überall abgemeldet.
instance-ways-password-alone = { $name } meldet sich nur noch mit dem Passwort an, bis wieder ein zweiter Schritt eingerichtet ist. Die Wiederherstellungscodes gelten nicht mehr, und { $name } wird überall abgemeldet.
instance-ways-make-sure = Stelle vorher außerhalb von Weaveling sicher, dass die Bitte wirklich von dieser Person kommt. Der Verlauf des Kontos zeigt, dass du das getan hast.
instance-ways-keep = Behalten
instance-ways-remove-passkey = Passkey entfernen
instance-ways-remove-key = Schlüssel entfernen
instance-ways-close = Schließen
operator-heading = Instanz verwalten
operator-you-are = Du verwaltest diese Weaveling-Instanz.
operator-become-heading = Verwaltung übernehmen
operator-become-hint = Gib den Code ein, den der Server beim Start ins Log geschrieben hat.
operator-code = Code
operator-become-confirm = Verwaltung übernehmen
operator-no-accounts = Diese Weaveling-Instanz hat keine Konten, also verwaltet sie auch niemand.
refused-account-locked = Dieses Konto ist gesperrt.
refused-not-an-operator = Das darf nur, wer diese Weaveling-Instanz verwaltet.
refused-operator-cannot-be-locked = Wer die Instanz verwaltet, kann nicht gesperrt werden.
refused-lock-reason-blank = Ein Konto zu sperren braucht einen Grund.
refused-lock-reason-control-character = Ein Grund darf keine Steuerzeichen enthalten.
refused-lock-reason-too-long = Ein Grund darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-account-id-invalid = Das ist keine gültige Konto-ID.
refused-account-not-found = Dieses Konto gibt es nicht.
instance-sections = Bereiche
instance-accounts-heading = Konten
instance-accounts-more = Mehr zeigen
instance-account-signed-up = Registriert am { $when }
instance-account-unverified = Adresse nicht bestätigt
instance-invitations-heading = Einladungen
instance-invite-confirm = Einladen
instance-invite-emails = E-Mail-Adressen
instance-invite-emails-hint = Trenne sie mit Kommas oder Leerzeichen oder füge eine Liste ein. Jede bekommt eine eigene Einladung.
instance-invitation-withdraw = Zurückziehen
instance-invitation-invite-again = Erneut einladen
instance-invitations-none = Gerade ist niemand eingeladen.
instance-invitations-more = Mehr Einladungen zeigen
instance-invitation-issued = Eingeladen am { $when }
instance-invitation-open = Offen bis { $when }
instance-invitation-expired = Abgelaufen am { $when }
instance-invitation-declined-address-has-account = Nicht nötig: Zu dieser E-Mail-Adresse gibt es schon ein Konto
instance-invitation-declined-turned-down = Abgelehnt
instance-account-operator = Verwaltet die Instanz
instance-account-locked = Gesperrt seit { $when }
instance-account-lock = Sperren …
instance-account-unlock = Entsperren
instance-account-leaving = Wird am { $when } gelöscht
instance-account-delete = Konto löschen …
instance-account-keep = Dieses Konto behalten
instance-delete-dialog = Das Konto von { $name } löschen?
instance-delete-hint = { $name } wird überall abgemeldet und kann sich nicht anmelden. Das Konto bleibt 30 Tage erhalten, bis zum { $until }, und bis dahin kannst du es behalten. Danach wird es gelöscht, zusammen mit den Projekten, in denen nur diese Person Mitglied ist. Stell vorher außerhalb von Weaveling sicher, dass das gewollt ist. Der Verlauf des Kontos zeigt, dass du das getan hast.
instance-delete-hand-over = { $name } ist die letzte Person, der Projekte gehören, in denen noch andere Mitglied sind. Sie muss sie zuerst übergeben.
instance-delete-confirm = Konto löschen
instance-lock-dialog = { $name } sperren
instance-lock-hint = { $name } wird sofort abgemeldet und kann sich erst wieder anmelden, wenn das Konto entsperrt ist. Der Grund wird mit der Sperre gespeichert und hier angezeigt.
instance-lock-reason = Grund
instance-lock-confirm = Sperren
refused-last-operator = Wer die Instanz als Letzte oder Letzter verwaltet, kann die Verwaltung nicht abgeben, sonst könnte niemand mehr diese Weaveling-Instanz verwalten.
refused-operator-address-not-verified = Nur ein Konto mit bestätigter Adresse kann die Instanz verwalten.
refused-locked-cannot-become-operator = Ein gesperrtes Konto kann die Instanz nicht verwalten.
refused-signing-up-by-invitation-only = Bei dieser Weaveling-Instanz kann man sich nur auf Einladung registrieren.
refused-invitation-invalid = Dieser Einladungslink ist ungültig oder funktioniert nicht mehr.
refused-invitation-expired = Diese Einladung ist abgelaufen. Bitte um eine neue.
refused-invitation-paused = Das Projekt dieser Einladung liegt im Papierkorb. Die Einladung lässt sich annehmen, sobald das Projekt wiederhergestellt ist.
refused-email-address-has-account = Zu dieser E-Mail-Adresse gibt es schon ein Konto. Melde dich stattdessen an.
refused-invitation-for-another-address = Diese Einladung ging an eine andere Adresse. Melde dich mit dieser Adresse an, um sie anzunehmen.
refused-invitation-not-by-an-operator = Bei dieser Weaveling-Instanz kann man sich nur auf Einladung registrieren. Bitte den Betreiber, dich einzuladen.
refused-totp-unavailable = Diese Weaveling-Instanz unterstützt die Anmeldung in zwei Schritten noch nicht. Bitte den Betreiber, sie einzurichten.
refused-totp-nothing-being-set-up = Das Einrichten der Anmeldung in zwei Schritten muss neu beginnen.
refused-totp-code-wrong = Das ist nicht der Code, den deine App zeigt. Warte auf den nächsten und versuche es noch einmal.
refused-recovery-code-wrong = Das ist keiner deiner Wiederherstellungscodes, oder er wurde schon benutzt.
refused-no-second-factor = Dieses Konto hat keine Anmeldung in zwei Schritten.
refused-keys-unavailable = Diese Weaveling-Instanz kann noch keine Schlüssel hinzufügen. Bitte den Betreiber, ihre öffentliche Adresse festzulegen.
refused-no-key-being-added = Das Hinzufügen des Schlüssels muss neu beginnen.
refused-no-key-being-asked = Die Abfrage des Schlüssels muss neu beginnen.
refused-key-refused = Aus der Antwort deines Browsers ließ sich kein Schlüssel für diese Weaveling-Instanz erstellen. Versuche es noch einmal.
refused-key-held-already = Dieser Schlüssel gehört schon zu einem Konto.
refused-no-such-key = Dieses Konto hat keinen solchen Schlüssel.
refused-key-id-invalid = Das ist keine gültige Schlüssel-ID.
refused-key-name-taken = Einer deiner anderen Schlüssel heißt schon so.
refused-key-name-blank = Ein Schlüssel braucht einen Namen.
refused-key-name-control-character = Der Name eines Schlüssels darf keine Steuerzeichen enthalten.
refused-key-name-too-long = Der Name eines Schlüssels darf höchstens { $max } Zeichen lang sein, dieser hat { $actual }.
refused-too-many-keys = Ein Konto hat höchstens 20 Schlüssel. Entferne zuerst einen.
refused-password-wrong = Das ist nicht dein Passwort.
refused-projects-to-hand-over = Du bist die letzte Person, der Projekte gehören, in denen noch andere Mitglied sind. Lass jedes davon zuerst noch jemand anderem gehören.
refused-no-deletion-pending = Für dieses Konto steht keine Löschung an.
refused-deletion-asked-by-the-operator = Wer diese Weaveling-Instanz verwaltet, hat die Löschung dieses Kontos veranlasst. Deshalb kann nur diese Person sie zurücknehmen.
refused-preferred-way-unknown = Wähle die App, einen Schlüssel oder den Weg, den du zuletzt genutzt hast.
refused-key-role-unknown = Ein Schlüssel ist entweder ein Passkey oder ein zweiter Schritt.
instance-account-appoint = Zum Verwalter ernennen
instance-account-dismiss = Als Verwalter abberufen
instance-appoint-dialog = { $name } zum Verwalter ernennen
instance-appoint-hint = { $name } kann diese Weaveling-Instanz dann wie du verwalten: die Konten auflisten, sperren und entsperren und andere zum Verwalter ernennen und abberufen.
instance-appoint-confirm = Ernennen
instance-dismiss-dialog = { $name } als Verwalter abberufen
instance-dismiss-hint = { $name } kann diese Weaveling-Instanz dann nicht mehr verwalten.
instance-dismiss-yourself-hint = Du kannst diese Weaveling-Instanz dann nicht mehr verwalten, und nur wer sie weiter verwaltet, kann dir die Verwaltung zurückgeben.
instance-dismiss-confirm = Abberufen
refused-public-url-missing = Diese Weaveling-Instanz weiß nicht, wo sie erreichbar ist, also führten ihre Einladungen nirgendwohin. Bitte die Person, die sie verwaltet, ihre öffentliche Adresse festzulegen.
refused-invitation-id-invalid = Das ist keine gültige Einladungs-ID.
refused-invitation-not-found = Diese Einladung gibt es nicht.
refused-invitation-already-accepted = Diese Einladung wurde schon angenommen.
refused-too-late-to-try-again = Diese Änderung ist zu alt, um sie noch einmal zu versuchen.
refused-listener-invalid = Das ist kein gültiger Empfängername.
refused-rebuild-unknown-list = Eine solche Liste gibt es nicht.
refused-rebuild-already-running = Diese Liste wird schon neu aufgebaut.

members-link = Mitglieder
members-link-of = Mitglieder: { $names }
share = Teilen
share-title = „{ $project }“ teilen
share-people = Wer Zugang hat
share-invited = Eingeladen
share-all-members = Alle Mitglieder und Einladungen
members-heading = Mitglieder
members-hint = Wer dieses Projekt lesen und schreiben darf.
members-you = (du)
members-unnamed = Name noch unbekannt
presence-here = Schreibt hier
presence-writing = { $name } schreibt hier
formatting = Formatierung
formatting-bold = Fett
formatting-italic = Kursiv
formatting-quote = Anführungszeichen
formatting-clear = Formatierung entfernen
formatting-link = Link
formatting-comment = Kommentieren (Strg+Alt+M)
formatting-link-address = Adresse des Links
formatting-link-set = Link setzen
formatting-link-remove = Link entfernen
formatting-link-refused = Nur Web- und E-Mail-Adressen können Links sein.
figure-toolbar = Bild
figure-small = Klein
figure-medium = Mittel
figure-full = Volle Breite
figure-remove = Bild entfernen
figure-missing = Bild nicht verfügbar
figure-caption = Bildunterschrift
image-uploading = { $name } wird hochgeladen…
image-choice-title = Bild einfügen
image-choice-whose = Wessen Bilder
image-choice-project = Dieses Projekt
image-choice-mine = Meine Bilder
image-choice-upload = Neu hochladen…
image-choice-none = Noch keine Bilder.
image-choice-more = Mehr anzeigen
image-choice-cancel = Abbrechen
image-choice-delete = Dieses Bild löschen
image-choice-delete-asking = Dieses Bild endgültig löschen?
image-choice-delete-confirm = Löschen
image-choice-delete-keep = Behalten
image-choice-in-use = Dieses Bild wird noch verwendet in:
image-choice-in-use-hint = Entferne es zuerst dort und lösche es dann.
image-choice-in-copy-hint = Eine Lesekopie behält ihre Bilder, bis sie gelöscht wird.
image-choice-here = Bild, hochgeladen am { $when }
image-choice-own = Dein eigenes Bild, hochgeladen am { $when }
image-choice-elsewhere = Bild in { $project }, hochgeladen am { $when }
image-choice-elsewhere-unnamed = Bild in einem anderen Projekt, hochgeladen am { $when }
image-copying = Bild wird eingefügt…
adding-insert = Einfügen
adding-image = Bild…
members-role-owner = Eigentümer:in
members-role-author = Autor:in
members-role-reader = Leser:in
roles-changed = Deine Rolle wurde zu { $role } geändert.
members-invite-someone = Jemanden einladen
members-role-owner-may = Lädt ein, ändert Rollen und löscht das Projekt.
members-role-author-may = Liest und schreibt.
members-role-reader-may = Liest nur.
members-role-of = Rolle von { $name }
members-remove = Entfernen
members-leave = Verlassen
members-sections = Bereiche
members-people = Personen
members-invited = Eingeladen
members-invite-as = Als
members-invite-people = E-Mail-Adressen oder Leute, mit denen du arbeitest
members-invite-people-hint = Trenne Adressen mit Kommas oder Leerzeichen. Leute, mit denen du arbeitest, erfahren es per Benachrichtigung; ihre Adressen werden nie gezeigt.
members-worked-with = Leute, mit denen du arbeitest
members-worked-with-in = Mit dir in { $projects }
members-only-owner = Einzige:r Eigentümer:in
members-last-owner-heading = Du bist einzige:r Eigentümer:in
members-last-owner-hint = Bevor du gehst, mach jemand anderen zur Eigentümer:in. Sonst könnte niemand mehr einladen, Rollen ändern oder dieses Projekt in den Papierkorb verschieben.
members-new-owner = Neue:r Eigentümer:in
members-candidate = { $name } ({ $role })
members-stay = Bleiben
members-hand-over = Übergeben und verlassen
members-alone-heading = Sonst ist niemand dabei
members-alone-hint = Dieses Projekt hat keine anderen Mitglieder. Würdest du es verlassen, wäre niemand mehr darin. Verschieb es stattdessen in den Papierkorb, wo es sich 30 Tage lang wiederherstellen lässt, oder lade jemanden ein und übergib es zuerst.
members-trash-project = Projekt in den Papierkorb verschieben

decimal-point = { "," }
size-bytes = { $amount }{ "\u00A0" }B
size-kilobytes = { $amount }{ "\u00A0" }KB
size-megabytes = { $amount }{ "\u00A0" }MB
size-gigabytes = { $amount }{ "\u00A0" }GB
size-terabytes = { $amount }{ "\u00A0" }TB

refused-asset-id-invalid = Das ist keine gültige Bild-ID.
refused-asset-not-an-image = Diese Datei ist kein Bild, das Weaveling verwenden kann. Lade ein JPEG-, PNG-, GIF- oder WebP-Bild hoch.
refused-asset-image-unreadable = Dieses Bild ließ sich nicht lesen. Vielleicht ist es beschädigt.
refused-asset-image-too-large = Dieses Bild ist zu groß. Es darf höchstens 50 Megapixel haben und keine Seite länger als 16.384 Pixel.
refused-asset-limit-reached =
    { $bound ->
        [upload] Ein Bild darf höchstens { $most } groß sein.
        [instance] Diese Weaveling-Instanz hat keinen Platz mehr für dieses Bild. Sie belegt { $used } von { $most }. Frag, wer sie verwaltet, nach mehr Platz.
        [account] Du hast keinen Platz mehr für dieses Bild. Du belegst { $used } von { $most }. Lösche, was du nicht mehr brauchst, unter Speicher in deinem Konto.
        [project] Dieses Projekt hat keinen Platz mehr für dieses Bild. Es belegt { $used } von { $most }. Lösche Bilder, die es nicht mehr verwendet, oder frag, wer diese Weaveling-Instanz verwaltet, nach mehr Platz.
       *[other] Für dieses Bild ist kein Platz mehr.
    }
refused-asset-no-account = Nur ein angemeldetes Konto kann eigene Bilder haben.
refused-asset-limit-uncountable = Diese Grenze ist zu groß.
refused-asset-sort-unknown = So lässt sich die Liste nicht sortieren.
refused-asset-type-unknown = Medien dieser Art lassen sich nicht auflisten.
refused-image-from-elsewhere = Ein Bild von anderswo wurde weggelassen. Nur Bilder, die du aus deinen eigenen Projekten kopiert hast, werden mitgenommen.
refused-asset-cursor-invalid = Die Liste lässt sich dort nicht fortsetzen. Lade sie neu.

storage-heading = Speicher
storage-used = { $used } von { $most } belegt
storage-used-unbounded = { $used } belegt
storage-lead = Alle Medien, die du hochgeladen hast, in Projekte und als deine eigenen.
storage-hint = Lösche, was du nicht mehr brauchst, um Speicher freizugeben.
storage-sort = Sortieren nach
storage-sort-newest = Neueste zuerst
storage-sort-largest = Größte zuerst
storage-media = Deine Medien
storage-none = Du hast noch nichts hochgeladen.
storage-own = Deine eigene Datei
storage-in-project = In { $project }
storage-in-a-project = In einem Projekt
storage-detail = { $size } · hochgeladen am { $when }
storage-more = Mehr anzeigen
storage-view = Größer zeigen
storage-view-close = Schließen
storage-used-in = Verwendet in
storage-use-picture = Dein Kontobild
storage-use-other = Etwas, das diese Version nicht kennt
storage-use-finding = Szene wird gesucht…
storage-use-scene-closed = Eine Szene, die du nicht öffnen kannst
storage-use-reading-copy = Lesekopie „{ $name }“
storage-use-reading-copy-until = Lesekopie „{ $name }“, gelöscht am { $day }
storage-use-finding-copy = Lesekopie wird gesucht…
storage-use-reading-copy-closed = Eine Lesekopie, die du nicht öffnen kannst
storage-delete = Löschen
storage-mark-picture = dein Profilbild
storage-mark-in-use = in Verwendung
storage-mark-read-only = nur lesend
storage-delete-heading = Diese Datei löschen?
storage-delete-hint = Die Datei wird endgültig gelöscht. Das lässt sich nicht rückgängig machen.
storage-delete-confirm = Datei löschen

size-unit-megabytes = MB
size-unit-gigabytes = GB
instance-storage-hint = Wie viel Speicher die Medien auf dieser Weaveling-Instanz belegen.
instance-storage-accounts = Konten
instance-storage-find = Konto suchen
instance-storage-find-hint = Name oder E-Mail-Adresse
instance-storage-none = Noch belegt kein Konto Speicher.
instance-storage-no-match = Kein Konto passt.
instance-storage-own-limit = Eigene Grenze
instance-storage-change-limit = Grenze ändern
instance-storage-limit-heading = Speichergrenze für { $name }
instance-storage-limit-hint = Ohne eigene Grenze gilt für das Konto die übliche Grenze für Konten.
instance-storage-limit-amount = Grenze
instance-storage-limit-unit = Einheit
instance-storage-limit-invalid = Gib eine Zahl größer als 0 ein.
instance-storage-limit-cancel = Abbrechen
instance-storage-limit-default = Übliche Grenze verwenden
instance-storage-limit-save = Speichern

instance-storage-projects = Projekte
instance-storage-find-project = Projekt suchen
instance-storage-find-project-hint = Projektname
instance-storage-no-projects = Noch belegt kein Projekt Speicher.
instance-storage-no-project-match = Kein Projekt passt.
instance-storage-owners = Eigentümer: { $names }
refused-picture-id-invalid = Das ist keine gültige Bild-ID.
refused-language-unknown = Diese Sprache spricht Weaveling nicht.
refused-asset-in-use = Diese Datei wird noch verwendet und lässt sich deshalb nicht löschen.
your-account-picture-hint = Wird im Kopfbereich und überall dort gezeigt, wo Mitglieder aufgelistet sind.
your-account-picture-choose = Bild auswählen…
your-account-picture-change = Bild ändern…
your-account-picture-remove = Bild entfernen
your-account-picture-unreadable = Diese Datei ließ sich nicht als Bild lesen.
picture-replaced-heading = Was soll mit deinem bisherigen Bild passieren?
picture-replaced-hint = Du kannst es als Datei in deinem Speicher behalten oder endgültig löschen.
picture-keep = Als Datei behalten
picture-delete = Löschen
picture-frame-heading = Wähle, was dein Bild zeigt
picture-frame-hint = Zieh das Bild, um es zu verschieben, und zoome mit dem Regler hinein. Der Kreis zeigt, was andere sehen.
picture-frame-move = Das Bild. Zieh es oder nutze die Pfeiltasten, um es zu verschieben.
picture-frame-zoom = Zoom
picture-frame-confirm = Dieses Bild verwenden
picture-removed-heading = Dein Bild entfernen?
picture-removed-hint = Du kannst das Bild als Datei in deinem Speicher behalten oder endgültig löschen.
picture-remove-keep = Entfernen, Datei behalten
picture-remove-delete = Entfernen und Datei löschen
your-account-security-on = Zweiter Schritt aktiv
your-account-security-off = Noch kein zweiter Schritt eingerichtet
your-account-codes-left = { $left } von 10 Wiederherstellungscodes übrig
your-account-security-manage = Sicherheit verwalten
your-account-storage-link = Deine Medien
your-account-notifications-hint = Wähle, wie du von Erwähnungen, von mit dir Geteiltem und von geänderten Rollen erfährst.
your-account-notifications-link = Wählen, wie du benachrichtigt wirst
links-open = Teilen…
copy-bar = Diese Kopie
watching = Beobachten
watching-told = Über neues Feedback zu dieser Kopie benachrichtigt werden
copy-watched = Du beobachtest diese Kopie.
links-title = Links zu „{ $copy }“
links-intro = Wer einem Link folgt, liest diese Kopie und kommentiert sie, sonst nichts vom Projekt. Die Kommentare bleiben, wenn ein Link zurückgezogen wird.
links-new = Neuer Link
links-none = Noch keine Links. Erstelle einen, um diese Kopie mit Leuten außerhalb des Projekts zu teilen.
links-joined = { $joined } beigetreten
links-joined-of = { $joined } von { $at_most } beigetreten
links-password = fragt nach einem Passwort
links-made = erstellt { $day }
links-withdrawn-on = zurückgezogen { $day }
links-copy = Link kopieren
links-withdraw = Zurückziehen
links-withdraw-asked = Niemand tritt mehr darüber bei, und wer beigetreten ist, kommt nicht mehr hinein. Die Kommentare bleiben.
links-withdraw-confirm = Endgültig zurückziehen
links-keep = Behalten
links-show-all = { $withdrawn ->
        [0] Alle { $count } Links zeigen
       *[other] Alle { $count } Links zeigen, davon { $withdrawn } zurückgezogen
    }
links-close = Schließen
links-new-title = Ein neuer Link
links-purpose = Wofür er ist
links-purpose-hint = Nur du und die anderen Autor:innen sehen das, um Links auseinanderzuhalten.
links-how-many = Wie viele beitreten dürfen
links-anyone = Alle mit dem Link
links-at-most = Höchstens
links-at-most-count = Höchstens so viele
links-counted = Gezählt wird, wer beitritt, nicht wer wiederkommt.
links-ask-password = Nach einem Passwort fragen
links-password-field = Das Passwort
links-password-once = Gib es jetzt weiter: Es wird nicht noch einmal gezeigt.
links-until = Der Link funktioniert, bis die Kopie schließt oder du ihn zurückziehst.
links-make = Link erstellen
links-tab = Links · { $count }
joined-tab = Wer beigetreten ist · { $count }
known-tab = Bekannte Gäste · { $count }
links-tab-short = Links
joined-tab-short = Beigetreten
known-tab-short = Bekannt
known-none = Noch kann niemand wieder eingeladen werden. Gäste erscheinen hier, sobald sie es beim Beitreten erlauben.
known-copy = hat { $copy } gelesen
known-contacted = zuletzt kontaktiert { $day }
known-with-account = hat ein Konto
known-invite = Zu { $copy } einladen
known-invited = Eingeladen
known-in-copy = In { $copy }
known-remove = Entfernen
known-remove-asked = { $name } entfernen?
known-remove-only-hint = Sie lesen weiter, wo sie beigetreten sind, aber du kannst sie nicht mehr wieder einladen, und sie bekommen keine Mail mehr, wenn sie erwähnt werden.
known-remove-entirely-hint = Als hätten sie selbst gebeten, vergessen zu werden: Ihr Zugang endet, ihre Entwürfe werden gelöscht, und ihr Name und ihre Adresse werden vergessen. Was sie geschickt haben, bleibt.
known-keep = Behalten
known-remove-only = Nur aus dieser Liste
known-remove-entirely = Ganz
links-invite = Per E-Mail einladen
invite-title = Per E-Mail einladen
invite-addresses = E-Mail-Adressen oder bekannte Gäste
invite-addresses-hint = Trenne sie mit Kommas oder neuen Zeilen, oder füge eine Liste ein. Jede Adresse bekommt einen eigenen Link, über den nur diese Person beitreten kann.
invite-remove = { $address } entfernen
invite-not-an-address = „{ $address }“ ist keine E-Mail-Adresse.
invite-too-many = Höchstens { $max } auf einmal.
invite-language = Sprache der Einladung
invite-language-hint = Die Mail ist in dieser Sprache geschrieben. Am Anfang steht hier die Sprache, in der du Weaveling nutzt.
invite-suggested = Bekannte Gäste
invite-known-told = Bekannte Gäste erfahren es in der Sprache, in der sie beigetreten sind.
invite-password-tell = Sag ihnen das Passwort selbst, per Mail, per Nachricht oder persönlich. Die Einladung sagt nur, dass der Link eins verlangt; das Passwort selbst steht nie darin.
invite-until = Die Links funktionieren, bis die Kopie schließt oder du sie zurückziehst.
invite-send = { $count ->
        [one] Einladung senden
       *[other] { $count } Einladungen senden
    }
links-for-one = für eine Person
links-known = bekannter Gast
links-told-by-notice = per Benachrichtigung
links-mail-again = Erneut mailen
links-mail-again-asked = Die Einladung erneut an { $address } mailen? Sie enthält denselben Link wie zuvor.
links-mail-again-confirm = Erneut mailen
links-more = Mehr zu { $link }
invited = { $count ->
        [one] Die Einladung ist unterwegs.
       *[other] { $count } Einladungen sind unterwegs.
    }
joined-none = Noch ist niemand beigetreten.
joined-through = über „{ $purpose }“
joined-on = beigetreten am { $day }
joined-with-account = hat ein Konto
joined-by-email = per E-Mail erreichbar
joined-no-email = keine E-Mail
joined-shut-out-on = ausgeschlossen am { $day }
joined-former-account = Ein ehemaliges Konto
joined-shut-out = Ausschließen
joined-let-back-in = Wieder hereinlassen
joined-shut-out-asked = { $name } ausschließen? Diese Person kann das Exemplar dann nicht mehr lesen und nicht mehr kommentieren. Das bereits gegebene Feedback bleibt. Nicht gesendete Entwürfe werden nach 7 Tagen verworfen, außer du lässt sie wieder herein.
joined-keep = Behalten
joined-shut-out-confirm = Ausschließen
joined-send-again = Link erneut senden
joined-send-again-asked = { $name } einen neuen Link senden? Er geht per Mail an die hinterlassene Adresse. Der bisherige Link funktioniert dann nicht mehr, und die Person wird auf allen Geräten abgemeldet, bis sie den neuen öffnet. Das bereits gegebene Feedback bleibt.
joined-send-again-confirm = Erneut senden
joined-sent-again = neuer Link gesendet
joined-not-sent-again = nicht gemailt
guest-shared-by = { $by } teilt mit dir
guest-shared = Mit dir geteilt
guest-open-until = offen für dein Feedback bis { $day }
guest-open = offen für dein Feedback
guest-password = Passwort
guest-password-hint = Der Zugriff erfordert ein Passwort.
guest-name = Dein Name
guest-name-hint = Die Autor:innen sehen ihn bei deinen Kommentaren.
guest-email = Deine E-Mail, wenn du magst
guest-email-hint = Wir schicken dir deinen eigenen Link, mit dem du von jedem Gerät zurückkommst. So können dich die Autor:innen auch erwähnen. Niemand sieht die Adresse.
guest-email-invited-hint = Aus deiner Einladung übernommen. Wir schicken dir deinen eigenen Link, um von jedem Gerät zurückzukommen. Ändere sie, oder lösche sie, wenn du lieber nicht möchtest.
guest-mentions-by-mail = Schreib mir eine Mail, wenn mich jemand erwähnt
guest-mentions-by-mail-hint = Wer daran arbeitet, kann dich in einem Kommentar erwähnen. Jede Mail sagt dir, wie du sie abbestellst.
guest-start = Lesen beginnen
guest-as-yourself = Als { $name } lesen
guest-as-yourself-hint = Deine Kommentare tragen deinen Namen. Du trittst nur dieser Kopie bei, nicht dem Projekt.
guest-as-guest-instead = Stattdessen als Gast beitreten
guest-for-account = Diese Einladung gilt deinem Konto. Melde dich an, dann findest du sie in deinen Benachrichtigungen.
guest-for-account-sign-in = Anmelden
guest-how-to-read = Wie möchtest du lesen?
guest-way-guest = Als Gast
guest-way-guest-hint = Nur ein Name. Kein Konto nötig.
guest-way-new-account = Mit einem neuen Konto
guest-way-new-account-hint = Alles, was mit dir geteilt wird, findest du an einem Ort.
guest-way-sign-up = Registrieren…
guest-sign-up-to-read = Registriere dich, um „{ $subject }“ zu lesen. Dann liest du es als du selbst.
guest-way-account = Mit deinem Konto
guest-way-account-hint = Melde dich hier an. Dann liest du als du selbst.
guest-way-sign-in = Anmelden…
guest-sign-in-to-read = Melde dich an, um „{ $subject }“ zu lesen. Dann liest du es als du selbst.
guest-another-way = Anders lesen
guest-own-link-title = Dein eigener Link
guest-own-link = Er bringt dich als dich selbst zurück, auf jedem Gerät. Behalte ihn für dich: Wer ihn hat, liest und schreibt als du.
guest-own-link-label = Dein eigener Link
guest-copy-own-link = Kopieren
guest-own-link-mailed = Wir haben ihn auch an deine E-Mail geschickt.
shared-with-you = Mit dir geteilt
shared-listings = Deine Listen
shared-with-you-tagline = Werke, die andere dir zum Lesen gegeben haben. Du gibst Feedback darauf; sie bleiben ihre.
shared-with-you-empty = Noch ist nichts mit dir geteilt.
shared-reading-copy = Leseexemplar
shared-reading-copy-by = Leseexemplar · geteilt von { $by }
shared-closed-on = für Feedback geschlossen am { $day }
shared-drafts-waiting = { $drafts ->
        [one] 1 Entwurf nicht gesendet
       *[other] { $drafts } Entwürfe nicht gesendet
    }
shared-joined = beigetreten am { $day }
guest-nowhere-title = Dieser Link führt nirgendwohin
guest-nowhere = Vielleicht wurde er zurückgezogen oder gelöscht. Frag die Person, die ihn dir geschickt hat.
guest-sign-in-nowhere = Ein Link aus einer Mail meldet dich einmal an, innerhalb von sieben Tagen. Dein eigener Link bringt dich weiterhin zurück.
guest-full-title = Über diesen Link kommt niemand mehr hinein
guest-full = Alle, für die er gedacht war, sind schon beigetreten. Bitte die Person, die ihn dir geschickt hat, um einen eigenen.
guest-closed-title = Das ist geschlossen
guest-closed = Es kann nicht mehr gelesen oder kommentiert werden.
guest-welcome-back = Willkommen zurück, { $name }
guest-reading-now = Du liest
guest-drafts-waiting = { $drafts ->
        [one] Dein Entwurf wartet auf dich.
       *[other] Deine { $drafts } Entwürfe warten auf dich.
    }
guest-go-on-reading = Weiterlesen
guest-open-comment = Kommentar öffnen
guest-no-session-title = Du liest hier nicht als Gast
guest-no-session = Öffne deinen eigenen Link, um weiterzulesen.
guest-menu = Menü für { $name }
guest-rename = Namen ändern
guest-rename-save = Speichern
guest-send-link = Meinen Link noch einmal schicken
guest-link-sent = Ein neuer Link ist auf dem Weg an deine E-Mail-Adresse. Der bisherige funktioniert nicht mehr, und deine anderen Geräte sind abgemeldet.
guest-link-not-sent = Dein Link konnte nicht geschickt werden. Versuch es gleich noch einmal.
guest-mentions-mail = Mail bei Erwähnung
guest-mentions-on = Wir schreiben dir, wenn dich jemand erwähnt.
guest-mentions-off = Wir schreiben dir nicht mehr, wenn dich jemand erwähnt.
guest-invite-again = Die Autorinnen und Autoren dürfen mich wieder einladen
guest-invite-again-hint = Sie dürfen dich später einladen, mehr von diesem Werk zu lesen. Du kannst das jederzeit zurücknehmen.
guest-invite-again-item = Wieder einladen erlaubt
guest-invite-again-on = Die Autorinnen und Autoren dürfen dich wieder einladen.
guest-invite-again-off = Die Autorinnen und Autoren laden dich nicht mehr ein.
guest-forget = Mich vergessen
guest-forget-title = Gehen und vergessen werden?
guest-forget-hint = Du verlässt dieses Werk als Gast. Deine Sitzungen enden auf allen Geräten, und deine Entwürfe werden gelöscht. Dein Name und deine Adresse werden vergessen. Deine Kommentare bleiben bei den Autorinnen und Autoren, ohne deinen Namen, außer du löschst sie unten. Das lässt sich nicht rückgängig machen.
guest-forget-confirm = Mich vergessen
guest-forget-block = Mich nicht wieder zu diesem Werk einladen
guest-forget-block-hint = Dafür wird nur ein Fingerabdruck deiner Adresse aufbewahrt, nie die Adresse selbst.
guest-forget-comments = Meine Kommentare löschen
guest-forget-comments-hint = Sie erscheinen dann als „Kommentar gelöscht“. Antworten anderer bleiben.
guest-forgotten-title = Du bist vergessen
guest-forgotten = Dein Name, deine Adresse und deine Entwürfe sind weg.
guest-forget-nowhere = Der Link, um dich zu vergessen, ist nicht vollständig. Kopiere ihn noch einmal vollständig aus der Mail.
guest-consent-not-saved = Das ließ sich nicht speichern. Versuch es gleich noch einmal.
guest-leave = Auf diesem Gerät verlassen
guest-not-left = Verlassen hat gerade nicht geklappt. Versuch es gleich noch einmal.
guest-not-you = Nicht du?
guest-shut-out-title = Du kannst das nicht mehr lesen
guest-shut-out = Die Autor:innen haben es für dich geschlossen. Was du ihnen geschickt hast, bleibt bei ihnen.
guest-own-link-again = Auf einem anderen Gerät beigetreten? Lass dir deinen eigenen Link noch einmal schicken
guest-own-link-again-email = Die E-Mail, mit der du beigetreten bist
guest-own-link-again-hint = Ein neuer Link geht dorthin. Der alte funktioniert nicht mehr, und wo er noch offen ist, wirst du abgemeldet.
guest-own-link-send = Schicken
guest-own-link-on-its-way = Wenn du mit dieser Adresse beigetreten bist, ist ein neuer Link unterwegs.
unsubscribed-title = Du bekommst keine Mails mehr von { $instance }
unsubscribed-hint = Niemand kann dir über diese Weaveling-Instanz noch Mails schicken lassen: keine Einladungen, keine Erwähnungen, keine Benachrichtigungen. Mails, um die du selbst bittest, etwa ein Code zum Anmelden, kommen weiterhin.
unsubscribed-undo = Mir wieder Mails schicken
unsubscribed-again-title = Du bekommst wieder Mails von { $instance }
unsubscribed-again-hint = Einladungen, Erwähnungen und Benachrichtigungen erreichen dich wie zuvor.
unsubscribed-redo = Mails doch abbestellen
unsubscribed-nowhere-title = Dieser Link führt nirgendwohin
unsubscribed-nowhere = Der Link am Ende einer Mail bestellt die Mails ab. Kopiere ihn noch einmal vollständig aus der Mail.
