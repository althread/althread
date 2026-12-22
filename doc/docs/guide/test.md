---
sidebar_position: 6
---

# Vérification et Tests

Althread permet de vérifier formellement le comportement de vos programmes. Il existe deux façons d'écrire des propriétés : les invariants simples et la logique temporelle linéaire (LTL). Les interblocages sont détectés automatiquement.

## Invariants Simples

Le bloc `always` permet de définir des propriétés simples sur l'état global du programme, qui doivent toujours être vraies, dans tous les états accessibles.

Exemple :
```althread
shared {
    let X: int = 0;
}

program A() {
    X = X + 1;
}

always {
    X >= 0;
}
```

:::info
Ici, le bloc `always` vérifie que la variable partagée `X` est toujours supérieure ou égale à 0. Il n'est pas possible d'accéder aux variables locales des processus.
:::

## Logique Temporelle (LTL)

Pour des propriétés plus complexes impliquant le temps et la causalité (ex: "si je fais une requête, j'obtiens toujours une réponse plus tard"), Althread propose le bloc `check`.

Le bloc `check` contient une formule LTL (Linear Temporal Logic).

### Opérateurs LTL

| Opérateur | Syntaxe Althread | Description |
|-----------|------------------|-------------|
| Toujours | `always ( P )` | P doit être vrai maintenant et pour tout le futur. |
| Éventuellement | `eventually ( P )` | P doit être vrai à un moment donné (maintenant ou plus tard). |
| Suivant | `next ( P )` | P doit être vrai à l'état suivant. |
| Jusqu'à | `( P ) until ( Q )` | P doit être vrai jusqu'à ce que Q soit vrai (Q doit arriver). |
| Implication | `if P { Q }` | Si P est vrai, alors Q doit être vrai. |

### Exemples de formules

**Sûreté (Safety) :** "Deux feux ne sont jamais verts en même temps"
```althread
check {
    always (Feu1_rouge || Feu2_rouge);
}
```

**Vivacité (Liveness) :** "Si le feu est rouge, il finira par devenir vert"
```althread
check {
    always ( if (Feu == ROUGE) { eventually (Feu == VERT) } );
}
```

**Réponse :** "Toute requête reçoit une réponse"
```althread
check {
    always ( if Requete { eventually Reponse } );
}
```

## Interblocages (deadlocks)

La vérification recherche aussi les interblocages, sans qu'il soit nécessaire d'écrire une propriété. Il y a interblocage quand au moins un processus n'est pas terminé, et que tous les processus restants attendent une condition ou un message qui n'arrivera jamais.

Dans cet exemple, chaque processus peut prendre une ressource, puis attendre pour toujours celle de l'autre :

```althread
shared {
    let A = false;
    let B = false;
}

program First() {
    await !A;
    A = true;
    await !B;
    B = true;
    A = false;
    B = false;
}

program Second() {
    await !B;
    B = true;
    await !A;
    A = true;
    B = false;
    A = false;
}

main {
    run First();
    run Second();
}
```

La vérification indique quels processus sont bloqués, et ce qu'ils attendent :

```
✗ Property violated: no deadlock
...
Deadlock: every remaining process is blocked
- First#1 at line 9 waits for shared variable `B`
- Second#2 at line 18 waits for shared variable `A`
If these processes are meant to wait forever, use --allow-deadlock.
```

Dans certains systèmes, il est normal que des processus attendent pour toujours, par exemple un serveur qui attend des requêtes. Dans ce cas, utilisez l'option `--allow-deadlock` en ligne de commande, ou décochez « Report deadlocks » dans les options du bouton **Check** de l'éditeur en ligne.

## Résultat de la vérification

Utilisez le bouton **Check** de l'éditeur en ligne, ou la commande :

```
./target/release/althread-cli check file.alt
```

Chaque propriété (l'absence d'interblocage, les conditions des blocs `always` et les blocs `check`) a son propre résultat. Le résultat global est l'un des suivants :

| Résultat | Signification | Code de retour |
|----------|---------------|----------------|
| Vérifié | Tous les états accessibles ont été explorés, et toutes les propriétés sont respectées. | 0 |
| Violé | Une propriété n'est pas respectée. Un contre-exemple, c'est-à-dire l'exécution qui mène au problème, est affiché. | 1 |
| Non conclusif | La limite du nombre d'états a été atteinte avant de trouver un problème : rien n'est prouvé. | 4 |

Le code de retour est 2 si les arguments sont incorrects, et 3 si le programme contient une erreur.

La limite est de 100 000 états par défaut. Elle se modifie avec l'option `--max-states <nombre>`, ou dans les options du bouton **Check**. Si la vérification n'est pas conclusive, vous pouvez augmenter la limite, ou réduire le modèle (moins de processus, des compteurs plus petits), car le nombre d'états augmente très vite avec le nombre de processus.

## Structure d'un projet de vérification

Il est recommandé de grouper vos propriétés dans plusieurs blocs `check` pour isoler les problèmes.

```althread
check {
    // Propriété critique
    always ( X > 0 );
}

check {
    // Propriété de fairness
    always ( if Requete { eventually Reponse } );
}
```

:::tip Fonction assert
Pour des vérifications impératives au sein du code des processus, consultez la documentation de la [fonction `assert()`](../api/built-in-functions.md).
:::