---
sidebar_position: 6
---

# Déboguer

Un programme concurrent peut fonctionner presque toujours, et échouer seulement pour un ordre d'exécution particulier. Cette page présente les outils qui permettent de trouver cet ordre et de le comprendre.

## Dans l'éditeur en ligne

L'éditeur propose trois façons d'exécuter le fichier ouvert :

| Bouton | Raccourci | Effet |
|--------|-----------|-------|
| **Run** | `Ctrl`/`Cmd` + `Entrée` | Exécute le programme une fois, dans un ordre aléatoire. |
| **Check** | `Ctrl`/`Cmd` + `Maj` + `Entrée` | Essaie tous les ordres possibles, pour trouver les interblocages et les propriétés violées. Voir [Vérification et Tests](./test.md). |
| **Step** | | Vous choisissez vous-même le processus qui avance à chaque étape. |

### Rejouer une exécution

Après une exécution, ou quand la vérification trouve un contre-exemple, une barre de temps permet de se déplacer d'une étape à l'autre, avec la souris ou avec les touches `←` et `→`. Les lignes exécutées par l'étape sont surlignées dans le code, et les onglets montrent la même étape :

- **Console** : ce que le programme a affiché.
- **Execution** : la liste des étapes, avec le processus qui a avancé.
- **Messages** : les messages envoyés et reçus par chaque processus.
- **States** : les variables partagées, les messages en transit et les variables locales de chaque processus. Après une vérification, le graphe des états est aussi affiché : cliquez sur un état pour l'inspecter, ou sur une transition pour voir les lignes exécutées.

Si le contre-exemple est une exécution infinie, la barre de temps indique les étapes qui se répètent.

### Exécuter pas à pas

Avec **Step**, l'onglet **Next step** liste les processus qui peuvent avancer et les messages qui peuvent être délivrés. Cliquez sur un choix ou tapez son numéro (`1` à `9`), et utilisez `Retour arrière` pour annuler la dernière étape.

## En ligne de commande

- `run --debug` affiche les lignes exécutées par les processus, et `run --verbose` l'état de chaque processus.
- `run --seed <seed>` rejoue la même exécution à chaque fois.
- `run --interactive` permet de choisir le processus qui avance.
- `random-search` essaie de nombreuses exécutions aléatoires, et indique la seed de la première qui échoue. Utilisez ensuite cette seed avec `run --seed`.
- `check` affiche les étapes du contre-exemple.

Les options sont décrites dans la section [Installation](./getting-started/installation.md).
