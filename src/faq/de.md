# Häufige Fragen

Diese Seite geht jedes Menü der Seitenleiste der Reihe nach durch: wofür es da ist, was Sie auf dem Bildschirm sehen und was am häufigsten gefragt wird. Alle Zahlen in den Bildschirmfotos sind Beispieldaten; jedes Bild trägt die Kennzeichnung „Beispieldaten“. Es ist weder Ihr Konto noch ein Handelsnachweis.

> Eine ausführliche Erklärung zu DCA und Grid finden Sie in der [Anleitung](#/guide). Diese Seite erklärt, wie die Menüs funktionieren.

## So ist die App aufgebaut {#layout}

![Übersicht: Seitenleiste links, Kopfzeile oben, Statusleiste unten](shot:dashboard)

Jede Seite hat denselben Aufbau:

- **Linke Seitenleiste:** die Menüs. Gruppen: Überblick, Bots, Analyse, Portfolio, Steuerung. Unten: **Einstellungen**, **Konto**, die Design-Schaltfläche und die Schaltfläche zum Einklappen.
- **Linker Bereich:** die Filter oder Einstellungen der Seite.
- **Mitte:** die eigentliche Arbeit der Seite: Tabellen, Formulare, Diagramme.
- **Rechter Bereich:** Zusammenfassungen und Status. In einem schmalen Fenster wird der rechte Bereich ausgeblendet; die Schaltfläche **Zusammenfassungsbereich** in der Kopfzeile öffnet ihn.
- **Kopfzeile (oben):** Seitentitel und Schaltflächen, die Modus-Kennzeichnung (**Simulation** oder **Simulation** + **LIVE**), das Abzeichen **Testnet-Börse**, wenn das Testnet genutzt wird, der Chip **BTC 30 T** (siehe [BTC und sein 50-Tage-Durchschnitt](#/faq?s=market-trend)), die Alert-Glocke, die Verbindungs-Chips für Börse und ribqa.com sowie Ihr Konto.
- **Statusleiste (unten):** Börsenverbindungen und die langsamste Latenz, die Verbindung zu ribqa.com, der BTC-Kurs, der Tresor (entsperrt oder gesperrt), die Mitgliedschaft (ohne Konto **Nicht angemeldet**) und die Versionsnummer.

**Ist die Kennzeichnung „Simulation“ eine Schaltfläche?** Nein, sie zeigt nur an. Dort steht **Simulation**, wenn alle Bots in der Simulation handeln, und **Simulation** + **LIVE**, wenn mindestens ein Bot mit Echtgeld handelt. Echtgeld wird pro Bot eingeschaltet.

**Was bedeuten die Punkte auf den Verbindungs-Chips?** Ein grüner Punkt heißt, dass die Verbindung funktioniert. Klicken Sie auf einen Chip, um sie sofort erneut zu prüfen. „kein Schlüssel“ auf dem Börsen-Chip heißt, dass im Tresor kein Schlüssel für diese Börse liegt; Simulations-Bots brauchen keinen.

**Was bedeutet die Zahl an der Alert-Glocke?** Ungelesene Alerts: Budget- oder Positionslimits voll, Stop-Loss ausgelöst, Trades geschlossen, heute geschlossene DCA-/Grid-Zyklen, durch einen Stop geschlossene DCA-/Grid-Zyklen, ein beendeter DCA-/Grid-Bot, automatische Tresorsperre, Server nicht erreichbar, das Einschalten der **Long-Pause**. Welche Alerts Sie bekommen, wählen Sie unter **Einstellungen → Benachrichtigungen**.

**Was bedeuten die Zahlen und Punkte in der Seitenleiste?** Die Zahl neben einem Bot-Menü ist die Anzahl der aktiven Bots. Die Zahl neben **Positionen & Orders** zählt offene Positionen und offene Zyklen. Ein Punkt neben **Risiko & Schutz** heißt, dass der Tagesstopp ausgelöst hat oder die **Long-Pause** aktiv ist oder keinen Wert hat, während ein TradingView- oder Pine-Bot läuft; ein **LIVE**-Chip dort heißt, dass mindestens ein Bot mit Echtgeld handelt.

**Was passiert, wenn ich das Fenster schließe?** Das Fenster wird ausgeblendet, und die App läuft im Infobereich der Taskleiste weiter (unter macOS in der Menüleiste), sodass die Bots weiter handeln. Beim ersten Mal weist ein Hinweis darauf hin. Klicken Sie auf das Symbol oder wählen Sie in seinem Menü **ribqa bot öffnen**, um das Fenster zurückzuholen. Um die App zu beenden, wählen Sie **Beenden** in diesem Menü.

**Was passiert beim Beenden?** Wenn Bots laufen, listet die App zuerst die Simulations-Bots und die Live-Bots auf, die anhalten werden. Stop-Loss-Orders, die bereits an der Börse liegen, bleiben dort, aber sonst verwaltet niemand diese Positionen, bis Sie die App wieder öffnen. Unter macOS zeigt Cmd+Q dieselbe Warnung. Hat ein Live-Einstieg seine Order gesendet und ist noch nicht verbucht, wartet das Beenden bis zu 10 Sekunden auf die Buchung. Läuft kein Bot, beendet sich die App sofort.

**Wie ändere ich das Design oder klappe die Seitenleiste ein?** Die Design-Schaltfläche unten in der Seitenleiste wechselt zwischen Hell → Dunkel → Hoher Kontrast → System. Der Pfeil daneben klappt die Seitenleiste ein; {{mod}}+B tut dasselbe.

**Warum erscheint der Sperrbildschirm?** Der Tresor (der verschlüsselte Speicher Ihrer Börsenschlüssel) sperrt sich nach einer festgelegten Zeit ohne Aktivität selbst: keine Maus-, Tastatur- oder Scroll-Eingabe im Fenster. Ein Tresor ohne Schlüssel bleibt entsperrt. Die Bots laufen weiter, während er gesperrt ist; die Sperre schützt nur die Oberfläche und die Schlüssel. Die Dauer wählen Sie unter **Einstellungen → Börsenschlüssel → Automatisch sperren nach**: von 5 Min. bis 1 Monat. Solange Echtgeld in einer offenen Position steckt, sperrt sich der Tresor nicht selbst.

**Was passiert, wenn ich die App ein zweites Mal öffne?** Es läuft nur eine Instanz. Ein erneutes Öffnen holt das offene Fenster nach vorn. Der TESTNET-Build und der Release-Build sind getrennte Apps und können nebeneinander laufen.

## Übersicht {#dashboard}

Die Übersicht zeigt auf einem Bildschirm, was läuft, was es verdient oder verloren hat und was Aufmerksamkeit braucht. Was die App nicht weiß, wird nicht geschätzt; ohne Daten bleibt ein Feld leer.

- **Linker Bereich:** **Bereich** (aktive Simulations- und Live-Bots), **Bots** (wie viele von jedem Typ laufen) und die Karte **Long-Pause**.
- **Mitte:**
  - Checkliste **Erste Schritte**: ein Bot eingerichtet, ein Bot aktiv. Ein DCA- oder Grid-Bot erledigt beide Schritte. Gibt es noch keinen Bot, verweist sie auf DCA Long Klassisch, eine Vorlage, die ihren Test bestanden hat. Ist alles erledigt, entfernt **Checkliste ausblenden** sie.
  - Kacheln: **Offener PnL jetzt**, **Heute realisiert**, **Netto-PnL, gesamt**, **Genutztes Tagesverlustlimit**, **Eingesetztes Kapital**.
  - Tabelle **Bot-Performance**: jeder Bot mit seinem Zustand, was er offen hat, **Offener PnL** (was ein Schließen von allem jetzt verbuchen würde), **Realisiert** (geschlossene Trades oder Zyklen, nach Gebühren), **Gesamt** (beides zusammen: ob der Bot im Plus oder im Minus liegt) und seiner **Bilanz**. Jeder Bot lässt sich hier starten und stoppen.
  - **Offene Positionen**: die offenen Simulationspositionen zum letzten Kurs, die schlechteste zuerst, mit dem Balken **Stop → Ziel**.
  - **Letzte Trades**: die letzten 10 geschlossenen Trades.
- **Rechter Bereich:** **Alerts**, die Karte **Tagesstopp** und, wenn ein Börsenkonto verbunden ist, der Bereich **Börsenkonto (echt)**.

**Enthalten die PnL-Kacheln DCA- und Grid-Bots?** Ja. **Heute realisiert** und **Netto-PnL, gesamt** rechnen die geschlossenen DCA-/Grid-Zyklen ein, nach Gebühren und Funding, gelöschte Bots eingeschlossen. Der Hinweis unter jeder Kachel teilt das auf: „TV/Pine x · DCA/Grid y“. „TV/Pine“ summiert die Positionen aus TradingView, Pine und Neuer Trade sowie die Ergebnisse stillgelegter Futures-, Spot- oder Pump-Bots; das **i** neben dem Kachelnamen sagt dasselbe. **Genutztes Tagesverlustlimit** zählt nur diese Trades.

**Was misst „Genutztes Tagesverlustlimit“?** Den heute realisierten Verlust aus geschlossenen Trades als Anteil des Tagesstopp-Limits. Das Limit ergibt sich aus dem simulierten Guthaben und dem Tagesstopp-Prozentsatz auf der Seite Risiko & Schutz. Nicht realisierte Verluste offener Positionen zählen nicht. DCA-/Grid-Zyklen zählen ebenfalls nicht: Diese Bots liegen außerhalb des Tagesstopps.

## Alle Bots {#all-bots}

![Alle Bots: Filter links, Bots nach Typ in der Mitte](shot:bots)

Alle Bots jedes Typs (TradingView, Pine, DCA, Grid) in einer Tabelle.

- **Linker Bereich (Filter):** Suche (Bot-Name oder Symbol), Typ, Zustand, Markt (Spot/Futures), Modus (Simulation/LIVE), Börse und **Filter zurücksetzen**. Die Filter bleiben in der Adresse erhalten.
- **Mitte:** vier Kacheln für die Bots auf der Seite: **Aktiv** (von wie vielen), **Offener PnL** (mit den offenen Positionen und Zyklen), **Realisiert** (nach Gebühren, gesamter Zeitraum) und **Gesamt**. Darunter ein Abschnitt pro Bot-Typ und **Signal-Bots**, wenn im Bestand noch einer ist. Die Seiten DCA-Bots und Grid-Bots beginnen mit denselben vier Kacheln für ihre eigenen Bots.
- **Rechter Bereich:** **BTC und sein 50-Tage-Durchschnitt**, eine Zusammenfassung pro Bot-Typ und **Handlungsbedarf**: Bots, die der Tagesstopp gestoppt hat, pausierte oder beendete DCA-/Grid-Bots.

**Was ist mit den Signal-Bots und der Signal-Seite passiert?** Die Signale wurden am 3. Nov. 2026 eingestellt. Die Signal-Seite und die Seite Signal-Bots gibt es nicht mehr, und es lassen sich keine neuen Signal-Bots anlegen. Ein Signal-Bot (Futures, Spot oder Pump), der davor gespeichert wurde, erscheint weiterhin unter Alle Bots, in einem eigenen Abschnitt **Signal-Bots** mit der Kennzeichnung **Stillgelegt**, zusammen mit seinen offenen Positionen. Er startet nie wieder. Seine offenen Positionen werden verwaltet, bis sie schließen, und Sie können sie selbst unter **Positionen & Orders** oder auf der eigenen Seite des Bots schließen.

**Was steht auf der Seite eines stillgelegten Signal-Bots?** Klicken Sie auf seinen Namen. Die Seite zeigt zuerst **Offener PnL**, **Realisiert**, **Gesamt** und **Bilanz**, dann seine offenen Positionen, jede mit einer Schaltfläche **Schließen**. Eine Simulationsposition schließt zum Live-Kurs. Für eine Echtgeld-Position geht eine echte Market-Order an die Börse, daher werden Sie gebeten, CLOSE einzugeben. Tabs: **Überblick**, **Trades** (geschlossene Trades und CSV), **Orders** (Take-Profit und Stop-Loss jeder offenen Position) und **Protokoll**. Ein Bot, der mit Echtgeld lief, behält seinen Bereich **Modus** mit **Zu Simulation wechseln**: **Positionen schließen und umstellen** schließt zuerst seine echten Positionen, **Später umstellen** stellt ihn auf Simulation um, sobald sie geschlossen sind.

**Kann ich noch nach Signalen handeln?** Ja, selbst. Der **TradingView-Bot** führt Ihre TradingView-Alerts aus: Indikator- oder Strategie-Alerts erreichen die App über das Relay von ribqa.com und öffnen, schließen oder drehen eine Futures-Position pro Paar, innerhalb der Grenzen, die Sie festlegen. Der **Pine-Bot** führt Ihr eigenes Pine-lite-Skript auf diesem Computer aus. Beide legen Sie unter **Neuer Bot** an.

**Warum kann ich einen Bot nicht löschen oder bearbeiten?** Ein Bot ohne offene Position hat **Löschen** in seiner Zeile und auf seiner Seite; ein Klick entfernt ihn, und **Rückgängig** bleibt 12 Sekunden auf dem Bildschirm. Ein Bot mit offenem Zyklus oder offener Position zeigt stattdessen **Stoppen und Position schließen**. Die Einstellungen finden Sie auf der eigenen Seite des Bots: Klicken Sie auf den Namen des Bots. Details im Abschnitt [DCA-Bots](#/faq?s=dca-bots).

## BTC und sein 50-Tage-Durchschnitt {#market-trend}

Der Chip **BTC 30 T** in der oberen Leiste und der Bereich **BTC und sein 50-Tage-Durchschnitt** unter Alle Bots, DCA-Bots und Grid-Bots zeigen BTC als Zahlen. Sie sagen nichts darüber, wohin sich der Markt bewegt. Kein Bot liest sie, außer der unten beschriebenen Option für Long-Grids, und auch die nur, wenn Sie sie einschalten.

- **Der Chip:** BTCs letzter Tagesschluss im Vergleich zum Schluss 30 Tage davor, in %. Ein Klick öffnet Alle Bots.
- **Der Bereich:** der letzte Tagesschluss, der **50-Tage-Durchschnitt**, der **Abstand zum Durchschnitt** (wie weit der Schluss darüber oder darunter liegt) und die **Änderung, letzte 30 Tage**.
- **Quelle:** tägliche BTC/USDT-Schlusskurse von Binance Spot, alle 15 Minuten gelesen.
- **Bei DCA- und Grid-Bots:** Ein Hinweis zeigt, wann der Bot gewinnt (bei steigendem oder fallendem Markt), wo der letzte BTC-Tagesschluss im Verhältnis zum 50-Tage-Durchschnitt liegt und, bei unveränderten Vorlagen, die Testdurchschnitte in Monaten, in denen BTC stieg, und in Monaten, in denen BTC fiel. Er wird zur Warnung, solange BTC auf der anderen Seite des Durchschnitts liegt als der Bot. Sie sehen ihn bei den Vorlagen, in den Erstellungsformularen und bei jedem Bot, den Sie starten können; bei einem laufenden Bot nur als Warnung. Er blockiert und verzögert den Start nie. Fehlen BTC-Daten, sagt der Hinweis das, und Start funktioniert wie gewohnt.
- **Die Testdurchschnitte:** Dezember 2024 bis Oktober 2026, 11 Monate mit steigendem und 12 mit fallendem BTC, gemessen am letzten Tagesschluss des Monats gegenüber dem letzten davor. Jeder Monat zählt gleich viel. Auf welcher Seite ein Monat liegt, steht erst nach seinem Ende fest. Bei geänderten Einstellungen gibt es keine Durchschnitte.
- **Long-Grids:** Das Formular bietet **Neue Zyklen anhalten, solange der BTC-Tagesschluss unter seinem 50-Tage-Durchschnitt liegt** an. Offene Zyklen laufen weiter. Diese Option wechselt erst nach 2 Tagesschlüssen in Folge auf der anderen Seite.

**Warum handeln die Bots nicht selbst nach diesen Zahlen?** Genau das haben wir vor dem Bau an zwei Jahren Daten getestet (8. Okt. 2026, Regeln vor dem Lauf festgelegt). Bei DCA senkte es den Drawdown des schlechtesten Bots um 5 bis 7 Punkte, keine neuen Deals zu starten, solange BTC unter seinem 50-Tage-Durchschnitt schloss, und es senkte die Rendite im Testzeitraum um etwa ein Drittel. Bei den Signal-Bots verloren Longs, die über dem Durchschnitt eröffnet wurden, und Shorts, die darunter eröffnet wurden, weniger als die übrigen, aber sie verloren trotzdem in 2 von 3 Zeiträumen Geld. Keines der Ergebnisse war stark genug, um die App danach handeln zu lassen. Die App zeigt die Zahlen, und Sie entscheiden.

## DCA-Bots {#dca-bots}

![Liste der DCA-Bots](shot:dca)

Ein DCA-Bot kauft während eines Zyklus stufenweise nach, wenn der Kurs fällt (Nachkauf-Orders), senkt so seinen Durchschnittspreis und verkauft die ganze Position am Take-Profit. Die ausführliche Erklärung steht in der [Anleitung](#/guide?s=dca).

- **Liste:** Name, Symbol, Markt, Zustand in Worten, Budget, Gesamt-PnL, realisiert, Drawdown, Zyklen. Jede Zeile hat die Steuerung des Bots: **Starten** (ein Bot, der noch nie lief) oder **Fortsetzen**, **Stoppen**, während er läuft (**Neue Einstiege pausieren**, sobald ein Zyklus offen ist), und **Stoppen und Position schließen**, wenn ein Zyklus offen ist, oder **Löschen**, wenn nichts offen ist. Ein Live-Bot, der in dieser Sitzung nicht scharf geschaltet ist, zeigt **Scharf schalten und starten** oder **Scharf schalten und fortsetzen**.
- **Schaltflächen in der Kopfzeile:** **DCA-Vorlagen**, **CSV exportieren** und **Neuer DCA-Bot**.
- **Rechter Bereich:** die Zusammenfassung der Bots und **Strategiebudget und Schutzschalter**: angegebenes Guthaben, Budgetgrenze der Strategie, **Von Bots reserviert**, **Frei unter der Grenze**, maximaler Hebel und der Portfolio-Schutzschalter.

![Seite eines DCA-Bots: Übersicht, offener Zyklus und Budgetbereich](shot:dca-detail)

Klicken Sie auf den Namen eines Bots, um seine Seite zu öffnen:

- **Tabs:** **Übersicht**, **Zyklen**, **Orders**, **Ausführungen**, **Einstellungen**, **Protokoll**. Ein Bot mit Echtgeld erhält zusätzlich **Echt vs. Simulation**.
- **Schaltflächen:** oben auf der Seite dieselbe Steuerung wie in der Zeile: **Starten** oder **Fortsetzen**, **Stoppen** oder **Neue Einstiege pausieren**, **Stoppen und Position schließen** oder **Löschen**. Der Zustand des Bots steht daneben, und das Ergebnis jedes Klicks erscheint in der Zeile darunter. **Duplizieren** steht in der Kopfzeile der Seite.
- **Rechter Bereich:** der Zustand des Bots, der Bereich **Echtgeld** und das Strategiebudget.

**Was bedeuten die Zustände eines Bots?**

| Zustand | Bedeutung |
|---|---|
| Wartet auf Einstieg | Aktiv, kein offener Zyklus; wartet auf seine Startbedingung |
| Im Zyklus | Aktiv mit offenem Zyklus |
| Pausiert: offener Zyklus wird verwaltet | Keine neuen Zyklen; der offene Zyklus wird bis zu seinem Take-Profit oder Stop verwaltet |
| Pausiert: Preisdaten älter als 3 Minuten | Seit 3 Minuten kein neuer Kurs; läuft von selbst weiter, wenn wieder Kurse kommen |
| Pausiert nach Stop-Loss | Ein Stop hat den letzten Zyklus geschlossen; kein neuer Zyklus, bis Sie auf **Fortsetzen** klicken |
| Gestoppt | Öffnet keine neuen Zyklen und hält keinen Zyklus |
| Beendet | Endgültig beendet nach einer Liquidation oder Verlusten; **Duplizieren** richtet ihn neu ein |

**Was ist der Unterschied zwischen Neue Einstiege pausieren, Stoppen und Position schließen und Löschen?**

- **Neue Einstiege pausieren:** keine neuen Zyklen. Ohne offenen Zyklus heißt die Schaltfläche **Stoppen**. Ein offener Zyklus wird weiter verwaltet, bis zu seinem Take-Profit oder Stop.
- **Stoppen und Position schließen:** Der offene Zyklus schließt sofort zum Marktpreis (Gebühren und Slippage eingerechnet), und der Bot stoppt. Ein Klick; die Zeile unter den Schaltflächen zeigt, wo er geschlossen hat, und das Nettoergebnis. Bei einem Live-Bot wird die echte Position an der Börse geschlossen und ihr Stop storniert.
- **Löschen:** Ein Klick entfernt den Bot aus dem Bestand, mit **Rückgängig** für 12 Sekunden, bevor irgendetwas gesendet wird. Seine Zyklen und Ausführungen bleiben im CSV-Export. Ein Live-Bot zeigt stattdessen **Auf Simulation umstellen und löschen**.

**Warum kann ich meinen Bot nicht löschen oder bearbeiten?** **Löschen** erscheint nur, wenn der Bot nichts offen hat; mit offenem Zyklus steht an derselben Stelle **Stoppen und Position schließen**. Solange ein Zyklus offen ist, lassen sich nur Name sowie Start-, Neustart- und Schutzeinstellungen ändern; Symbol, Budget, Hebel und Strategieeinstellungen sind gesperrt. Um sie jetzt zu ändern, nutzen Sie **Stoppen und Position schließen**, bearbeiten den Bot und klicken dann auf **Starten**. Ein Bot mit Echtgeld lässt sich erst bearbeiten, wenn er wieder in der Simulation ist; **Auf Simulation umstellen und löschen** erledigt beides mit einem Klick, sobald seine echte Position geschlossen ist.

**Was passiert nach einem Stop-Loss?** Jeder Stop-Ausstieg pausiert den Bot: der Hebel-Stop, Ihr eigener Stop-Loss bei einem DCA-Bot und **Stop außerhalb des Bereichs** bei einem Grid. Der Zustand lautet „Pausiert nach Stop-Loss“, und die Bot-Seite nennt den gestoppten Zyklus, den Kurs, die Zeit und das Nettoergebnis. Kein neuer Zyklus öffnet sich, bis Sie in dieser Zeile oder über die Steuerung auf **Fortsetzen** klicken; nichts startet von selbst neu. Ein Live-Bot, der in dieser Sitzung nicht scharf geschaltet ist, zeigt **Scharf schalten und fortsetzen** und verlangt zuerst LIVE. Dasselbe passiert, wenn der Börsen-Stop eine echte Position schließt.

**Was bedeutet „Pausiert: Preisdaten älter als 3 Minuten“?** Der Bot hat seit 3 Minuten keinen neuen Kurs erhalten und wartet, statt mit einem alten zu handeln. Meist ist es ein kurzer Ausfall der Börse oder der Internetverbindung. Kommen wieder Kurse, läuft der Bot von selbst weiter und verarbeitet die verpassten Minuten der Reihe nach; ein Klick auf **Fortsetzen** hilft nicht. Auch das Schließen des Zyklus ist erst möglich, wenn ein Kurs ankommt, weil die App nie zu einem alten Kurs schließt. Ein neuer Bot hilft nicht: Er nutzt dieselbe Kursquelle.

**Was passiert mit meinen Bots, wenn ich die App neu starte?** Simulations-Bots, die aktiv waren, laufen von selbst weiter, die ältesten zuerst, aber nur, wenn sie die Startprüfungen erneut bestehen: Hebel innerhalb des Maximums der Risikostufe, gültige Einstellungen, die Budgetobergrenze und das Guthaben. Ein Bot, der eine Prüfung nicht besteht, bleibt gestoppt, und seine Seite nennt den Grund („Nach dem Neustart nicht fortgesetzt“). Ein Bot, dessen offener Zyklus sich nicht lesen lässt, bleibt ebenfalls gestoppt. Ein Bot mit Echtgeld kommt gestoppt zurück und wartet auf Sie. Offene Zyklen gehen nicht verloren: Die Zeit, in der die App geschlossen war, wird verarbeitet, und der Zyklus wird weiter verwaltet. Eine Zwangsschließung, die vor dem Neustart keinen Kurs fand, bleibt vorgemerkt und wird erneut versucht.

**Was ist die Budgetobergrenze? Ich bekomme „Über der DCA/Grid-Budgetobergrenze“.** Die Budgets aller DCA- und Grid-Bots zusammen dürfen einen Anteil des simulierten Guthabens nicht überschreiten, den die Risikostufe festlegt:

| Risikostufe | Vorsichtig | Ruhig | Ausgewogen | Ambitioniert | Gierig |
|---|---|---|---|---|---|
| DCA-/Grid-Budget gesamt | 20 % | 30 % | 40 % | 60 % | 80 % |

Beispiel: Bei einer Neuinstallation (1000 USDT simuliertes Guthaben, Vorsichtig) dürfen alle DCA-/Grid-Bots zusammen höchstens 200 USDT reservieren. Die Fehlermeldung zeigt, was frei ist, und die Obergrenze. Um sie anzuheben, erhöhen Sie unter Risiko & Schutz den Wert **Simuliertes Guthaben (USDT)** oder die Risikostufe. Gestoppte Bots ohne Zyklus reservieren nichts.

**Was ist das Mindestbudget?** Das kleinste Budget, bei dem jede Order des Bots mindestens so groß ist wie die kleinste Order, die das Paar annimmt: 5 USDT bei den meisten Paaren, bei einigen mehr (BTCUSDT-Futures nimmt etwa 0,002 BTC, beim heutigen Kurs etwa 93 USDT). Das Feld Budget und der Bereich **Zusammenfassung** zeigen es als **Mindestbudget**. Ein neuer Bot startet mit einem Budget, das die App akzeptiert: dem Budget der Vorlage, wenn es unter die Obergrenze passt, sonst mindestens dem Minimum, auf einen glatten Betrag aufgerundet. Erreicht kein Budget unter der Obergrenze das Minimum, behält das Formular das Budget und nutzt weniger Nachkauf-Orders (DCA) oder Grid-Intervalle, sagt das neben dem Feld (zum Beispiel „An 200 USDT angepasst: 1 statt 4 Nachkauf-Orders“) und bietet **Rückgängig** an. Bei einem DCA-Bot hat der Stop die Nachkauf-Orders jenseits von ihm bereits entfernt („8 Nachkauf-Orders → 4“), daher zählt die Anpassung ab den verbliebenen Orders. Ein Budget, das Sie eingeben, wird nie erhöht. Passen selbst die wenigsten Orders nicht, nennt das Feld das tatsächliche Minimum und verlinkt auf die Risikostufe.

**„Ein anderer Bot handelt bereits dieses Paar, diesen Markt und diese Seite“?** Auf demselben Paar, Markt und derselben Seite darf immer nur ein Bot laufen; sonst würden sich ihre Orders vermischen. Pausieren Sie den anderen Bot oder wählen Sie ein anderes Paar.

**Warum kann ich den Hebel nicht erhöhen?** Der Hebel ist durch die Risikostufe begrenzt: Vorsichtig 2x, Ruhig 3x, Ausgewogen 5x, Ambitioniert 10x, Gierig 20x. Spot ist immer 1x. Senken Sie die Stufe unter den Hebel eines Bots, hält dieser Bot neue Zyklen an („Hebel über dem Maximum Ihrer Risikostufe“).

**Wie stelle ich einen DCA-Bot auf Echtgeld um?** Nur in einem Build mit Echtgeld und nur bei Binance-Futures-Bots. Im Bereich **Echtgeld** des Bots müssen die drei Punkte unter **Vor dem Wechsel zu Echtgeld** erfüllt sein: ein verifizierter Binance-Handelsschlüssel, ein Stop (der Hebel-Stop, Ihr eigener Stop-Loss oder ein Drawdown-Stop) und kein offener Simulationszyklus. Klicken Sie dann auf **Auf Echtgeld umstellen** und geben Sie LIVE ein. Die ersten 3 Zyklen laufen als Pilotphase in kleiner Größe (eine Position von etwa 100 USDT); **Pilotphase beenden** schaltet auf volle Größe. Echtgeld bleibt nach einem Neustart der App eingeschaltet. Solange der Bot mit Echtgeld läuft oder echte Positionen hält, kann sich seine Börse nicht ändern.

**Was zeigt der Tab „Echt vs. Simulation“?** Jede echte Ausführung neben der Ausführung der Simulation im selben Moment: die Preisdifferenz (Slippage), ihre Kosten in USDT und die Verzögerung. Positive Slippage sind Kosten.

## Grid-Bots {#grid-bots}

![Liste der Grid-Bots](shot:grid)

Ein Grid-Bot legt gleichmäßig verteilte Kauf- und Verkaufsorders über einen Preisbereich und sammelt kleine Gewinne, während der Kurs darin hin und her pendelt. Die ausführliche Erklärung steht in der [Anleitung](#/guide?s=grid).

![Seite eines Grid-Bots](shot:grid-detail)

Liste, Bot-Seite, Schaltflächen, Zustände, Budgetobergrenze und Löschregeln sind dieselben wie bei DCA-Bots; der Abschnitt [DCA-Bots](#/faq?s=dca-bots) gilt auch für Grid. Speziell für Grid:

**Was bedeutet „Pausiert: Preis außerhalb der Grid-Spanne“?** Der Kurs hat den Handelsbereich des Bots verlassen. Grid-Orders arbeiten innerhalb des Bereichs, daher wartet der Bot und läuft weiter, wenn der Kurs zurückkommt.

**Warum gibt es überhaupt keine Ausführungen?** Für eine Ausführung muss sich der Kurs um den Abstand zwischen zwei Grid-Stufen bewegen. In einem ruhigen Markt sind Stunden ohne Ausführung normal. Der Tab **Orders** auf der Seite des Bots zeigt die wartenden Kauf- und Verkaufsstufen.

**Welche Grid-Vorlagen haben die Tests bestanden?** Keine. Nur zwei DCA-Vorlagen haben bestanden: DCA Long Klassisch und DCA Long Weit. Grid-Vorlagen sind zum Lernen und Ausprobieren da; probieren Sie sie zuerst in einem [Backtest](#/faq?s=backtest) aus.

## Neuer Bot {#new-bot}

![Neuer Bot: die Bot-Typen](shot:bot-new)

Die Seite, auf der Sie einen Bot-Typ wählen. Vier Karten: **DCA-Bot**, **Grid-Bot**, **TradingView-Bot** und **Pine-Bot**. Jede Karte sagt, wie dieser Typ handelt, wofür er passt (**Geeignet für**), **Ihre Bots** dieses Typs (wie viele, wie viele aktiv) und bei DCA und Grid, wie viele seiner **Vorlagen** ihre Prüfungen bestanden haben. DCA- und Grid-Karten haben **Aus einer Vorlage** und **Leer**; die Karten für TradingView und Pine öffnen ihre eigenen Seiten. Der Bereich **Simulation und Echtgeld** über den Karten erklärt, wie ein Bot von der Simulation zu Echtgeld wechselt. Auch die Taste N öffnet diese Seite.

![Das Formular für DCA-Bots](shot:dca-new)

Das DCA- oder Grid-Formular:

- **Bot:** Name, Markt, Richtung (DCA) oder Grid-Modus, Paar, **Budget**, **Hebel** und **Margin-Modus** (immer isoliert).
- **Orders und Ausstiege** (DCA) oder **Grid**-Einstellungen.
- Einstellungen für Start und Neustart.
- **Schutz:** **Drawdown-Stop des Bots**, **Neue Zyklen anhalten, solange die Long-Pause aktiv ist**, bei Long-Grids **Neue Zyklen anhalten, solange der BTC-Tagesschluss unter seinem 50-Tage-Durchschnitt liegt**, der Portfolio-Schutzschalter.

Der Bereich **Zusammenfassung** rechts zeigt das Mindestbudget, ob das Budget unter die Obergrenze passt, die Order-Leiter, die geschätzte Liquidation und den schlechtesten Fall. Was jede Einstellung bedeutet, erfahren Sie über den Link „Was bewirkt jede Einstellung?“ über dem Formular.

Ein leeres Formular **Neuer DCA-Bot** startet mit der Leiter von DCA Long Klassisch, mit eingeschaltetem Drawdown-Stop, eingeschalteter Long-Pause-Option und eingeschaltetem Portfolio-Schutzschalter. Ein Hinweis darüber nennt die Vorlagen, die ihre Prüfungen bestanden haben; ein leeres Grid-Formular sagt, dass 0 von 4 Grid-Vorlagen bestanden haben.

**Was ist der Unterschied zwischen Bot erstellen und Erstellen und starten?** **Erstellen und starten** ist die Hauptschaltfläche: Sie speichert den Bot und startet ihn mit einem Klick; sein Budget muss in das passen, was jetzt unter der Obergrenze frei ist. **Bot erstellen** speichert den Bot und lässt ihn gestoppt. Wird der Start abgelehnt, ist der Bot trotzdem angelegt, und seine Seite nennt den Grund.

**Warum verlangt die App, „Liquidation möglich, kein Stop“ zu bestätigen?** Die Zusammenfassung zeigt einen Liquidationskurs, und nichts schließt die Position davor: Der Hebel-Stop steht auf 0, und der Stop-Loss (DCA) oder **Stop außerhalb des Bereichs** (Grid) ist aus. Dazu gehört auch ein Short-DCA bei 1x: Ein 1x-Short wird liquidiert, wenn sich der Kurs ungefähr verdoppelt.

**Wo liegt der Stop?** Jeder DCA- und Grid-Bot erhält einen Stop aus seinem Hebel. **Größter Verlust auf die Margin am Stop** ist standardmäßig 20 %, und der Stop liegt diesen Anteil geteilt durch den Hebel vom durchschnittlichen Einstieg entfernt: bei einem 2x-Long 10 % darunter, bei 5x 4 % (bei einem Short darüber). Er liegt nie jenseits von 80 % des Abstands zur Liquidation; legt diese Grenze den Stop fest, sagt das Formular das. Das Formular zeigt die Zeile an, zum Beispiel „Stop: 10 % unter dem durchschnittlichen Einstieg · höchstens 20 % der Margin bei 2× Hebel“. Nachkauf-Orders, die der Stop zuerst erreichen würde, fallen vom tiefen Ende weg, und das Formular sagt, wie viele übrig bleiben („8 Nachkauf-Orders → 4“). Bleibt keine Nachkauf-Order übrig, sagt das Formular, dass der Bot einmal kauft. Bei einem Grid erhalten Kaufstufen unter einem Long-Stop (Verkaufsstufen über einem Short-Stop) keine Order, und ein Grid, dessen Stop eine Seite ganz ohne Order ließe, wird abgelehnt. Ein Bot, der ohne Stop gespeichert wurde, zeigt auf seiner Seite „Kein Stop-Loss gesetzt“, mit **Diesen Stop verwenden**. Schalten Sie Ihren eigenen **Stop-Loss ab durchschnittlichem Einstieg** (DCA) ein, ersetzt er diesen Stop. Steht der Margin-Verlust auf 0, ist der Hebel-Stop aus. Ein Stop-Ausstieg pausiert den Bot (siehe [DCA-Bots](#/faq?s=dca-bots)).

**Warum wird mein Stop-Loss abgelehnt?** Ein DCA-Stop-Loss muss jenseits der letzten Nachkauf-Order und vor dem Liquidationskurs jeder Order der Leiter liegen; ein Stop jenseits der Liquidation würde nie auslösen. Wenn Sie den Stop-Loss einschalten, schlägt das Formular einen passenden Wert vor.

## Vorlagen {#presets}

![Liste der Vorlagen](shot:presets)

DCA- und Grid-Vorlagen, getestet an vergangenen Kursen. Jede hat ihre Testergebnisse und ein Ergebnis der Prüfungen. Jede Zahl gilt pro Bot und Monat: jeden Monat ein neuer 1000-USDT-Bot pro Paar; ein Zyklus, der am Monatsende noch offen ist, läuft weiter, bis er schließt. Es ist nicht ein einzelner Bot, der monatelang läuft.

- **Prüfungen bestanden:** alle vier Prüfungen bestanden: Gewinn in jedem Datenzeitraum, das Testintervall über null, jeder Testmonat positiv, keine Liquidation.
- **In Prüfung:** hat im ursprünglichen Testfenster alle vier Prüfungen bestanden, aber eine spätere Wiederholung mit einem angebrochenen Monat hat nicht jede Prüfung bestätigt. Die Vorlage bleibt, mit diesem Monat angezeigt, bis zur angesetzten erneuten Auswertung.
- **Nicht bestanden:** mindestens eine Prüfung ist fehlgeschlagen; die fehlgeschlagene wird genannt.

Die Seite zeigt zuerst, wie oft jedes Ergebnis beim angezeigten Typ vorkommt, das Datum der nächsten Auswertung und die Tageszahl der laufenden Simulation.

![Ergebnisseite einer Vorlage](shot:preset)

Klicken Sie auf eine Vorlage, um ihre Einstellungen, die Ergebnisse pro Datenfenster und die Testmethode zu sehen. **In Simulation starten** erstellt daraus einen Simulations-Bot und startet ihn mit einem Klick; eine Zeile über der Liste nennt den Bot und sein Budget, mit einem Link zu ihm und **Rückgängig**. **Anpassen** öffnet stattdessen das Formular mit der Vorlage; **Backtest** öffnet sie auf der Seite Backtest.

**Kann ich eine Vorlage mit „Nicht bestanden“ verwenden?** Ja, in der Simulation. **In Simulation starten** startet sie wie jede andere, und die Zeile unter der Liste sagt, dass sie ihre historischen Prüfungen nicht bestanden hat. Probieren Sie sie zuerst in einem Backtest aus.

**Was, wenn ich die Einstellungen einer Vorlage ändere?** Name und Budget können Sie frei ändern. Ändern Sie eine andere Einstellung, beschreiben die Ergebnisse der Vorlage Ihren Bot nicht mehr; das Formular sagt das, und der Bot wird ohne Verknüpfung zur Vorlage gespeichert. Auch das Paar zählt. Das Banner nennt die Paare, auf denen die Vorlage getestet wurde. Reine BTC-Vorlagen brauchen BTCUSDT; auf jedem anderen Paar entfällt die Verknüpfung. Bei Vorlagen, die auf einer Rangliste getestet wurden (zum Beispiel die Top 5 nach Volumen oder die Paare der Altcoin-Vorlage auf den Rängen 6 bis 15), sagt das Banner, dass Ihr Paar nicht gegen diese Liste geprüft wird.

**Was ist die Spalte „Simuliert seit 8. Okt.“?** Seit dem 8. Okt. 2026 rechnet der Server jede Vorlage alle 6 Stunden vorwärts, mit demselben Simulator und denselben Einstellungen wie in ihrem Test: jeden Monat ein neuer 1000-USDT-Bot pro Paar, 1x, die Coin-Liste des Monats, Gebühren, Slippage und Funding eingerechnet, offene Zyklen zum letzten Schlusskurs bewertet. Darin steckt niemandes Geld; sie zeigen, wie sich jede Vorlage nach dem Ende ihres Tests schlägt. Die Spalte zeigt die Gesamtrendite seit dem Start, nicht pro Monat; die Testspalte gilt pro Bot und Monat. In den ersten 30 Tagen zeigt die Spalte die Zahl der Tage (zum Beispiel **3/30 T**), und es gibt keine Rangfolge: Ein paar Wochen zeigen vor allem, was der Markt getan hat. Die eigene Seite der Vorlage zeigt die Zahlen ab dem ersten Tag, mit diesem Hinweis.

**Was bedeutet „Mit der vorherigen Stop-Regel getestet“?** Die Ergebnisse der Vorlagen entstanden mit dem alten Stop der jeweiligen Vorlage. Seit 0.4.0 nutzt jede DCA- und Grid-Vorlage den Hebel-Stop, und ein Bot pausiert nach einem Stop-Loss. Die Kennzeichnung steht neben jeder Zahl aus diesen Tests: auf dieser Seite, unter Neuer Bot, im Bot-Formular und unter Vor dem Handel. Die Durchschnitte für Monate mit steigendem und fallendem BTC tragen sie nicht, denn sie stammen aus einem neueren Lauf mit dem aktuellen Stop.

**Zeigen diese Ergebnisse künftige Gewinne?** Nein. Sie sind eine Simulation an vergangenen Kursen mit den angezeigten Kosten; kein Handelsnachweis und keine Prognose.

## Backtest {#backtest}

![Backtest: Laufeinstellungen links, frühere Läufe in der Mitte](shot:backtest)

Probieren Sie ein DCA- oder Grid-Setup an vergangenen Kursen aus. So testen Sie am risikoärmsten, bevor Echtgeld ins Spiel kommt.

- **Linker Bereich (Laufeinstellungen):** Bot-Typ, **Intervall** (15m, 1h, 4h, 1d), **Zeitraum** (30 Tage bis 2 Jahre oder eigene Daten; höchstens 3 Jahre) und alle Einstellungen des Bots.
- **Backtest starten** startet den Lauf; währenddessen wird der Fortschritt beim Laden der Kerzen angezeigt. Es läuft immer nur ein Lauf.
- **Läufe:** die letzten 50 Läufe, auf diesem Computer gespeichert. Jede Zeile zeigt das Nettoergebnis, den maximalen Drawdown, die Zyklen und die Datenabdeckung.

![Ein Backtest-Bericht](shot:backtest-report)

Der Bericht zeigt Netto-PnL, geschlossene Zyklen, maximalen Drawdown, Gebühren, die tiefste Nachkauf-Order, Liquidationen, die Kapitalkurve und die Zyklustabelle. **Bearbeiten und erneut ausführen** öffnet das Formular mit denselben Einstellungen.

**Warum muss ich mich für einen Backtest anmelden?** Die historischen Kerzen kommen mit Ihrer Sitzung vom Server von ribqa.com.

**Die „Abdeckung“ im Bericht ist niedrig. Ist das ein Problem?** Die Abdeckung ist der Anteil der angeforderten Kerzen, die angekommen sind. Unter 95 % erscheint eine Warnung; ein Ergebnis auf lückenhaften Daten ist weniger verlässlich.

**Zeigt ein Backtest genau, was der Bot tun würde?** Nein. Gebühren sind eingerechnet, aber Futures-Funding, die Long-Pause und Risikoschranken werden nicht simuliert. Der Bericht weist darauf hin. Der Drawdown wird an den Schlusskursen des gewählten Kerzenintervalls gemessen, während Simulations-Bots 1-Minuten-Kerzen nutzen; ein längeres Intervall zeigt weniger vom Drawdown.

## Anleitung {#guide}

![Die Seite Anleitung](shot:guide)

Das Handbuch in der App für DCA- und Grid-Bots: wie sie funktionieren, Rechenbeispiele, jede Einstellung, Risikorechnung, Backtests, Echtgeld und ein Glossar. Die Liste **Inhalt** links springt zwischen den Abschnitten; die Links „Was bewirkt jede Einstellung?“ in den Formularen führen zum passenden Abschnitt. Die Anleitung gibt es auf Englisch, Türkisch und Deutsch; andere Sprachen öffnen den englischen Text.

## Positionen & Orders {#positions}

![Positionen & Orders: Tab Simulation](shot:positions)

Alles, was offen ist. Simulation und Echtgeld stehen auf getrennten Tabs und werden nie vermischt.

- **Tab Simulation:** die offenen Positionen von TradingView-, Pine- und stillgelegten Signal-Bots, mit dem letzten **Preis** und **PnL jetzt**, sowie die offenen Zyklen der DCA-/Grid-Bots. Filter links (Symbol, Bot, Richtung); rechts die Summen, der offene PnL von Positionen und Zyklen und das Engagement im Verhältnis zum angegebenen Guthaben.

**Was ist „PnL jetzt“?** Was ein Schließen der Position zum letzten Kurs verbuchen würde: Gebühren eingerechnet, in USDT und in % des Kapitals der Position, mit derselben Rechnung wie beim geschlossenen Trade. Die Engine liest den Kurs alle 4 Sekunden, solange eine Position offen ist; eine Position, die sie noch nicht bewertet hat, zeigt **Warte auf Preis**, nie eine Schätzung. Der Balken **Stop → Ziel** zeigt, wo der Kurs zwischen dem Stop (links) und dem Ziel (rechts) steht; die Markierung ist der Einstieg.
- **Tab Börse:** die echten Positionen auf jeder Börse, deren Schlüssel im Tresor liegt.

![Tab Börse: echte Positionen auf dem Binance-Konto](shot:positions-exchange)

**Sendet die Schaltfläche Schließen eine echte Order?**

- **Im Tab Simulation:** nein. Die Position wird zum Live-Kurs verbucht. **Alle schließen** schließt jede Simulationsposition und jeden DCA-/Grid-Zyklus und verlangt, dass Sie CLOSE eingeben. Läuft ein DCA-/Grid-Bot mit Echtgeld, wird auch seine Binance-Position geschlossen; der Dialog sagt das.
- **Im Tab Börse:** ja. Jedes **Schließen** und **Alle schließen** sendet eine echte reduce-only-Market-Order an die Börse, die die Position hält, und verlangt, dass Sie CLOSE eingeben. Das funktioniert auf jeder Order-Börse, deren Schlüssel der Tresor annimmt (Börsenschlüssel zeigt die Liste). Es ist der einzige manuelle Schreibzugriff, den die App in jedem Build erlaubt.

**Wann gilt eine Schließung als erledigt?** Erst wenn das Konto auf diesem Symbol keine Position mehr zeigt. Bleibt ein Rest, sendet die App eine weitere Reduce-Order; der Stop wird nicht storniert, und nichts wird verbucht, bis das Konto keine Position mehr zeigt. **Alle schließen** versucht jede Position, auch wenn eine fehlschlägt, und listet danach die Positionen auf, die noch offen sind.

**Warum sind die Schaltflächen im Tab Börse grau?** Ist der Kontostand älter als 60 Sekunden, warten die Schließen-Schaltflächen auf einen frischen; auf veralteten Daten geht keine echte Order hinaus.

**Was bedeutet der Chip „Kein Börsen-Stop“?** Die Börse hat für eine echte Position keinen Schutz-Stop bestätigt. Die App arbeitet daran, sie zu schützen; wenn Sie diesen Chip sehen, prüfen Sie die Position zusätzlich an der Börse.

## Verlauf & Statistik {#history}

![Verlauf & Statistik](shot:history)

Geschlossene Trades und Leistungsstatistiken.

- **Linker Bereich (Filter):** Symbol, Zeitraum (heute, 7, 30 oder 90 Tage), Bot, Richtung und Ausstiegsgrund.
- **Mitte:**
  - Summen: **Netto-PnL**, Trefferquote, **Profitfaktor**, **Max. Drawdown**, Trades, **Durchschnittlicher Trade**, **Bester Trade** und **Schlechtester Trade**.
  - **Netto-PnL im Zeitverlauf**: die laufende Summe nach jedem geschlossenen Trade und darunter das Nettoergebnis jedes UTC-Tages (Gewinne nach oben, Verluste nach unten).
  - **Nach Bot**, **Nach Ausstiegsgrund** und **Nach Symbol**: Trades, Bilanz (am Ziel / am Stop geschlossen), Netto- und Durchschnittsergebnis für jeden Eintrag.
  - Die Trade-Tabelle, dann der Abschnitt **DCA-/Grid-Zyklen** mit den geschlossenen Zyklen, nach Gebühren und Funding, gelöschte Bots eingeschlossen.
- **Rechter Bereich:** **Auswahl** (angezeigte Trades, Zeitraum, Long / Short, Gewinne / Verluste) und **Serien** (die aktuelle Serie und die längsten Serien von Gewinnen und von Verlusten).
- **CSV exportieren** in der Kopfzeile schreibt die Trades in eine Datei; **Alte übersprungene Signale exportieren (vor 0.4.0)** schreibt das Protokoll der übersprungenen Signale, das die Signal-Bots bis zur Einstellung der Signale geführt haben.

**Folgen die Zahlen den Filtern?** Ja. Jede Zahl auf der Seite, Summen, Diagramm und Aufschlüsselungen eingeschlossen, wird über die Trades berechnet, die nach dem Filtern übrig bleiben, mit denselben Regeln wie die Summen an anderen Stellen der App. Die Summen oben gelten für geschlossene Trades; die DCA-/Grid-Zyklen haben in ihrem Abschnitt eigene Summen, und die Übersicht addiert beides.

**Werden echte Trades und Simulations-Trades zusammengezählt?** Nein. **Statistikbereich** wechselt zwischen **Simulation** und **Echtgeld** (**Testnet** im Testnet-Build); beides wird nie zusammengezählt.

## Risiko & Schutz {#risk}

![Risiko & Schutz: das Risiko auf einen Blick, die Abschnitte und die Risikostufe](shot:risk)

Alle Limits und Schutzeinstellungen an einem Ort. Änderungen gelten sofort. Die Liste **Abschnitte** links springt zu jedem Teil und zeigt seinen Zustand.

- **Aktuelles Risiko** (oben): **Wenn jeder Stop greift** (was alle offenen Positionen an ihren aktuellen Stops verbuchen würden, Gebühren eingerechnet), **Verbleibend bis zum Tagesstopp** (mit der Angabe, ob ihn das Greifen aller Stops auslösen würde), **Eingesetztes Kapital**, **Genutztes DCA-/Grid-Budget** und **Verbleibend bis zum Schutzschalter**.
- **Offenes Risiko**: jede offene Position mit ihrem aktuellen Stop (**Beim Einstieg**, sobald der Breakeven-Schritt aktiv ist), wie weit der Kurs davon entfernt ist und was sie dort verbuchen würde. Größter Verlust zuerst.
- Danach die Risikostufe und ihre Limits, der Tagesstopp, die **Long-Pause**, die LIVE-Schranke, die Notfallsteuerung sowie DCA-/Grid-Budget und Schutzschalter. Rechts: das Engagement pro Bot und die Fernsteuerung per Telefon.

**Wie wird „Verbleibend bis zum Tagesstopp“ berechnet?** Der Tagesstopp löst aus, wenn das heute realisierte NETTO-Ergebnis das Limit erreicht (einen Anteil des simulierten Guthabens). Ein heutiger Gewinn vergrößert den Spielraum; ein Verlust verbraucht ihn. Nicht realisierte Verluste zählen erst, wenn eine Position schließt.

**Was ändern die Risikostufen?**

| Stufe | Max. Hebel | Max. Positionen (pro TradingView- oder Pine-Bot) | Kapital pro Position | Tagesstopp | DCA-/Grid-Budget |
|---|---|---|---|---|---|
| Vorsichtig | 2x | 3 | 2 % | 2 % | 20 % |
| Ruhig | 3x | 5 | 4 % | 4 % | 30 % |
| Ausgewogen | 5x | 8 | 6 % | 6 % | 40 % |
| Ambitioniert | 10x | 12 | 10 % | 10 % | 60 % |
| Gierig | 20x | 20 | 15 % | 15 % | 80 % |

Jeder Prozentsatz bezieht sich auf den Wert **Simuliertes Guthaben (USDT)**. Wählen Sie Gierig, erscheint eine Warnung, und Sie müssen **Ich verstehe das Risiko** bestätigen.

**Kann ich mein eigenes Tagesverlustlimit festlegen?** Ja, aber nur ein strengeres. Geben Sie einen lockereren Wert ein als die Grenze der Stufe, bleibt die Grenze der Stufe in Kraft.

**Was macht die Live-Bereitschaftsprüfung?** Sie liest in einem Durchgang alles, was Echtgeld braucht: Binance-Endpunkt, Schlüssel nur mit Handelsrecht, Ihre Uhrzeit im Vergleich zu Binance, Futures-Guthaben, One-Way-Positionsmodus, Positionen ohne Bot, Tagesstopp, **Long-Pause**, Mitgliedschaft und Live-Bots. Jede Zeile ist mit **OK**, **Prüfen** oder **Blockiert** markiert; eine Zeile mit einem Problem hat einen Link **Behebung** zu der Stelle, an der es sich beheben lässt. Sie liest nur; es wird keine Order gesendet. **Jetzt prüfen** führt sie erneut aus.

**Was ist die Long-Pause?** Eine Schranke, die ribqa.com setzt. Sie hat drei Zustände. **Aus**: Kein Einstieg wird angehalten. **An**: Neue Long-Einstiege warten; Shorts laufen weiter. **Kein Wert**: Einstiege, die diesen Wert brauchen, werden abgelehnt. Ein DCA- oder Grid-Bot folgt ihr nur, wenn in seinem Formular **Neue Zyklen anhalten, solange die Long-Pause aktiv ist** angehakt ist; offene Zyklen laufen in jedem Fall weiter. Der Status erscheint in der Übersicht, hier unter Risiko & Schutz und als Punkt neben **Risiko & Schutz** in der Seitenleiste.

**Was tue ich im Notfall?** Im Abschnitt **Notfall**:

- **Alle Bots stoppen:** dasselbe wie **Stoppen** bei jedem aktiven TradingView- und Pine-Bot. Keine neuen Einstiege; offene Positionen werden weiter verwaltet.
- **Alle DCA- und Grid-Bots pausieren**.
- **Alle DCA- und Grid-Zyklen schließen** (CLOSE eingeben).

Um echte Positionen an einer Börse zu schließen, nutzen Sie **Positionen & Orders → Börse**.

## Einstellungen {#settings}

![Einstellungen: Tab Allgemein](shot:settings-page)

Die Abschnitte stehen links, jeder mit seinem aktuellen Zustand (Sprache und Design, angezeigte Alerts, Telefon, Anzahl der Schlüssel, Version). Der rechte Bereich zeigt diese Installation auf einen Blick: Version, Update-Status, Build, wohin Binance-Orders gehen, der Tresor, die Schlüssel, das Telefon und die angezeigten Alerts, dazu Links zur Hilfe.

- **Allgemein:** **Sprache** (mit Vorschau für Zahlen, Beträge, Datum und Zeitzone), **Design** (Hell, Dunkel, Hoher Kontrast, System, jeweils mit Vorschau) und **Tastenkürzel**. Zum Beispiel: {{mod}}+1…9 öffnet die Menüs, N öffnet einen neuen Bot, {{mod}}+B klappt die Seitenleiste ein.
- **Benachrichtigungen:** welche **Hinweise in der App** die Glocke zeigt, gruppiert nach Schutz, Bots und Trades sowie Markt und Verbindung. Jede Zeile sagt, wann der Alert auslöst und wie viele gerade aktiv sind. Das Ausblenden blendet nur den Hinweis aus; die Bots reagieren trotzdem darauf.
- **Geräte:** das Koppeln für die Fernsteuerung per Telefon, was ein gekoppeltes Telefon kann und was nicht, und wie das Koppeln geschützt ist.
- **Börsenschlüssel:** Ihre API-Schlüssel, welchen Schlüssel Sie hinzufügen sollten, Verbindungstests, der Tresor und sein Passwort.
- **Info:** Version und Build, Updates, Installationsdetails (System, WebView2, Endpunkte, Datenordner) mit **Diagnosedaten kopieren** für den Support, wohin Ihre Daten gehen, die Lizenz und der Quellcode sowie der Kontakt. **Diagnosedaten kopieren** lässt den Pfad des Datenordners und die Bestands-ID weg.

![Tab Börsenschlüssel: gespeicherte Schlüssel und der Tresor](shot:accounts)

**Welchen Binance-Schlüssel sollte ich hinzufügen?** Einen Schlüssel nur mit Handelsrecht, **Auszahlungen aus** und Futures-Recht an. Die App prüft die Rechte des Schlüssels beim Hinzufügen bei Binance und lehnt Schlüssel ab, die Auszahlungen erlauben. Schlüssel und Secret liegen nur auf diesem Computer, im verschlüsselten Tresor; sie werden nie an einen Server gesendet.

**Welche Börsen können echte Orders platzieren?** Vorerst nur Binance Futures. Binance-Orders wurden im Binance-Testnetz vollständig durchgespielt. Die App kennt 14 Börsen. Sieben haben einen Order-Weg, und jede geht erst live, wenn ihre eigenen Testnetz-Durchläufe bestanden sind: Binance hat sie bestanden, Bybit, OKX, Bitget, Gate, BingX und Deribit noch nicht, daher lässt sich Echtgeld für sie nicht einschalten. Ihre Schlüssel funktionieren weiterhin für die Kontoansicht und zum Schließen von Positionen im Tab **Börse**. Deribit hat keine isolierte Margin pro Position und bleibt daher auch nach seinem Durchlauf für neue Einstiege gesperrt. Die anderen sieben (HTX, Phemex, CoinEx, Kraken Futures, Bitfinex, Hyperliquid, WOO X) liefern nur Kursdaten und Simulationshandel und nehmen keinen Schlüssel an. Die Orders von Hyperliquid werden in seinem Testnetz geprüft und sind in diesem Build nicht enthalten. WOO X ist in diesem Release nicht für echte Orders vorgesehen. Kraken Futures hat kein Testnetz für die Prüfung. Die Tabelle **Börsen** unter **Börsenschlüssel** zeigt, wo jede steht. MEXC liefert nur Kursdaten: Es öffnet Futures-Orders per API nur für zugelassene institutionelle Konten. Bot-Entscheidungen nutzen auf jeder Börse Binance-Kurse. „Kursquellen“ in der Statusleiste zählt die Börsen, deren Kurse die App liest, auch reine Kursquellen, die nicht in dieser Tabelle stehen.

**Was ist der Tresor, und was, wenn ich sein Passwort vergesse?** Der Tresor ist der verschlüsselte Speicher Ihrer Schlüssel auf diesem Computer. Es gibt keine Passwort-Wiederherstellung: Wenn Sie es vergessen, löscht **Tresor zurücksetzen** den Tresor und jeden Schlüssel darin, und Sie fügen Ihre Schlüssel neu hinzu. Solange Echtgeld in einer offenen Position steckt, lässt sich der Tresor nicht sperren oder zurücksetzen, und Schlüssel lassen sich nicht ändern: **Entfernen** listet dann die Live-Bots auf, die ihn halten, mit einem Link zu jedem. Sonst genügt für **Entfernen** ein Klick, mit **Rückgängig** für 12 Sekunden.

**Wie ändere ich die Zeit für die automatische Sperre?** Unter **Automatisch sperren nach** im Tab **Börsenschlüssel**: 5 Min., 15 Min., 30 Min., 1 Std., 4 Std., 8 Std., 12 Std., 24 Std., 1 Woche oder 1 Monat. Die Zeit zählt ab Ihrer letzten Aktivität im Fenster. Ein Tresor ohne Schlüssel bleibt entsperrt. Lange Zeiten bedeuten, dass die Schlüssel offen bleiben, solange der Computer eingeschaltet ist.

![Tab Geräte: Koppeln eines Telefons](shot:settings-devices)

**Was kann ich von meinem Telefon aus tun?** Ein gekoppeltes Telefon kann den Status der Bots sehen, die Bots stoppen und alles schließen; die Arbeit bleibt auf diesem Computer. **QR-Code erstellen** erzeugt einen einmal nutzbaren Code, der 2 Minuten gilt. Geben Sie den Code nicht weiter und machen Sie kein Bildschirmfoto davon.

![Tab Info: Version und Updates](shot:settings-about)

**Wie kommen Updates an?** Die App prüft kurz nach dem Start und alle 6 Stunden. Gibt es eine neue Version, installiert **Installieren und neu starten** sie. Nach jedem Neustart werden Positionen und Zyklen wiederhergestellt, und Simulations-Bots, die aktiv waren, laufen von selbst weiter, wenn sie ihre Startprüfungen erneut bestehen; der Abschnitt [DCA-Bots](#/faq?s=dca-bots) listet sie auf. Ein Bot mit Echtgeld kommt gestoppt zurück und wartet auf Sie. Jedes Update wird vor der Installation gegen den in die App eingebauten Signaturschlüssel geprüft. Solange Echtgeld offen ist, werden keine Updates installiert.

## Konto {#account}

![Seite Konto: das ribqa.com-Konto](shot:account)

Ihr ribqa.com-Konto. Abgemeldet zeigt die Seite, was ohne Konto läuft, dazu **Anmelden** und **Kostenloses Konto erstellen**. Angemeldet stehen oben: Ihr Name und Ihre E-Mail-Adresse, Status und Tarif der Mitgliedschaft, **Aktualisieren** und **Abmelden**.

- **Mitgliedschaft:** Tarif, Abo-Status, gültig bis (**Kein Enddatum** während der offenen Beta) und **Zuletzt geprüft**: wann die App die Mitgliedschaft zuletzt bei ribqa.com gelesen hat (bei der Anmeldung, beim Start und über **Aktualisieren**).
- **Wofür ein Konto nötig ist:** Live-Bots, Backtests auf dem Kerzenverlauf von ribqa.com, die Marktprüfungen vor einem Einstieg (Funding und Orderbuchtiefe), TradingView-Alerts, Nachrichten vom Telegram-Bot von ribqa.com und das Koppeln eines Telefons. DCA-, Grid- und Pine-Bots in der Simulation laufen ohne Konto.
- **Anmeldung auf diesem Computer:** der Dienst, wo die Anmeldung gespeichert ist ({{keychain}}) und dass sich der TESTNET-Build getrennt anmeldet.
- **Auf ribqa.com verwalten:** Profil und Passwort, Abrechnung und API-Schlüssel öffnen sich auf der Website.
- **Rechter Bereich:** Mitgliedschaft, Tarif, ob Live-Bots Trades eröffnen dürfen, die Verbindung zu ribqa.com und die Anzahl der Börsenschlüssel.

**Abmelden** fragt vorher nach. Simulations-Bots laufen weiter. Live-Bots eröffnen nichts Neues, bis Sie sich wieder anmelden; ihre offenen Trades werden weiter verwaltet. Bots, Positionen, Verlauf und Börsenschlüssel bleiben auf diesem Computer.

**Brauche ich ein Konto?** Für die Simulation nicht. Legen Sie beim ersten Start ein Tresor-Passwort fest, danach können Sie DCA-, Grid- und Pine-Bots in der Simulation erstellen und ausführen. Auf den Risikostufen Vorsichtig und Ruhig brauchen der Pine-Bot und Neuer Trade Funding- und Orderbuchdaten, die ribqa.com nur an angemeldete Nutzer sendet; ohne Anmeldung eröffnen sie nichts, und die Seite sagt das. Echtgeld braucht immer ein angemeldetes, aktives ribqa.com-Konto. **Anmelden** finden Sie in der Kopfzeile, auf der Seite Konto und neben jeder Funktion, die es braucht.

**Ich nutze auch den TESTNET-Build. Warum soll ich mich dort anmelden?** Jeder Build legt seine eigene Anmeldung und seinen eigenen Tresor-Eintrag getrennt ab ({{keychain}}); Anmelden, Abmelden oder Zurücksetzen des Tresors in einem Build berührt den anderen daher nicht. Melden Sie sich einmal im TESTNET-Build an. Sein Tresor zieht in den eigenen Eintrag des Builds um, wenn Sie ihn dort zum ersten Mal entsperren.
