# 0001 – MIDI statt Audio als Eingabe

**Datum:** 2026-12-18 · **Status:** angenommen

## Kontext
Die Idee ist „Song rein, Klavierübung raus“. Einen fertigen Audiomix (MP3) in einzelne Noten zu zerlegen (Transkription, Quellentrennung) ist ein eigenes, schweres Problem.

## Entscheidung
Der MVP liest MIDI-Dateien. Für fast jeden Song gibt es MIDI, und sie enthalten Tonhöhe, Zeit und Spuren schon exakt.

## Folgen
Schneller sichtbarer Fortschritt. Audio-Transkription bleibt eine optionale Erweiterung später.
