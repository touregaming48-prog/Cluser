---
id: email-webmail
name: Gmail & Webmail
category: Communication
description: Lecture, tri et rédaction de brouillons d'emails en toute sécurité (Gmail, Outlook Web)
keywords: gmail, mail, email, outlook, webmail, courriel, brouillon
---
- Utilise `browser_extract()` en priorité pour lire la boîte de réception ou un fil en ~5 ms sans capture d'écran.
- Raccourcis rapides Gmail : `c` (nouveau message), `r` (répondre), `e` (archiver), `/` (rechercher).
- Le corps du message est généralement un champ `contenteditable` : utilise `type_text` (pris en charge nativement par l'extension Browser Bridge).
- Rédige d'abord en **brouillon** et appelle `request_user_takeover` (ou demande une confirmation explicite) **avant** d'envoyer tout email externe, sensible ou contenant des pièces jointes financières.
- Ne saisis jamais de mot de passe, code 2FA ou information bancaire dans un formulaire webmail.
