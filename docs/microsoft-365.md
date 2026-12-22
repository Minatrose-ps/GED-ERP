# Liaison Microsoft 365 : à transmettre au service informatique

Cette liaison est **facultative**. Elle relie un espace projet de SilverDoc à son dossier Teams sans passer par le client OneDrive du poste. Si les équipes Teams sont déjà synchronisées par OneDrive, elle n'apporte rien de plus.

## Inscription de l'application (Microsoft Entra)

1. Microsoft Entra › Inscriptions d'applications › Nouvelle inscription. Nom : SilverDoc. Comptes de cet annuaire uniquement. Pas d'URI de redirection.
2. Authentification › autoriser les **flux de clients publics** (connexion par code d'appareil). Aucun secret n'est créé.
3. API autorisées › Microsoft Graph › autorisation **déléguée** `Files.ReadWrite.All` (et `offline_access`). Accorder le consentement de l'administrateur si l'annuaire l'exige.
4. Donner à l'utilisateur l'**ID d'application (client)** et l'**ID de l'annuaire (locataire)**.

L'autorisation est déléguée : SilverDoc agit au nom de la personne connectée et n'atteint que les fichiers auxquels elle a déjà accès. Si une règle d'accès conditionnel bloque la connexion par code d'appareil, il faut une exception pour cette application.

Adresses utilisées : `login.microsoftonline.com`, `graph.microsoft.com`, et `*.sharepoint.com` pour le contenu des fichiers.

## Dans SilverDoc

⚙ Réglages › ☁ Microsoft 365 : saisir les deux identifiants, se connecter avec le code affiché, puis coller le lien du dossier (Teams, onglet Fichiers, ⋯, Copier le lien) pour l'espace projet voulu.

## Ce que fait la synchronisation

- Toutes les deux minutes tant que SilverDoc est ouvert, ou avec le bouton Synchroniser. Copie locale : `%APPDATA%\SilverDoc\Teams\`.
- Rien n'est jamais supprimé dans Teams. Un fichier supprimé dans Teams est mis de côté dans le sous-dossier `.corbeille` de la copie locale.
- Un fichier modifié des deux côtés est gardé en double : « … (version de ce poste) ».
- Un fichier ouvert dans Word ou verrouillé attend le passage suivant.
- Une nouvelle version n'est envoyée que si le fichier n'a pas changé dans Teams entre-temps.

Le jeton de connexion est dans `%APPDATA%\SilverDoc\m365-jeton.json`, lisible par la session Windows de l'utilisateur. Il n'est ni dans la base, ni dans ses sauvegardes, ni envoyé à l'interface. « Se déconnecter » l'efface.
