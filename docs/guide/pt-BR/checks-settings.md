---
id: checks-settings
title: Configurações das checagens
group: reference
place: settings/checks
tour: checks-settings
---

# Configurações das checagens

[Configurações › Checagens](bardo:go/settings/checks) guarda quando o Bardo avisa de algo em um vídeo antes de ele sair: material de terceiros, os trechos que você comenta, vídeos parecidos demais e uma imagem que fica igual por tempo demais. [Mostre para mim](bardo:tour/checks-settings).

Os números são regras práticas do Bardo, não de uma rede nem de uma lei, e passar de um deles nunca bloqueia nada. Digite um número e aperte Enter, ou saia do campo: um número entre dois passos, ou fora dos limites abaixo, vira o mais próximo que cabe. Eles valem para todos os canais e vão junto no [arquivo de configurações](backup.md#settings-file).

<a id="reuse-threshold"></a>
## Aviso de reúso

**Avisar acima de** é a parte de material de terceiros num corte (mídia encontrada, clipes feitos a partir dela e importações declaradas que não são suas) acima da qual a Edição e as revisões do render, do envio e da exportação mostram um [aviso](editor.md#reuse). Começa em 40% e vai de 10% a 90% em passos de 5.

<a id="excerpts"></a>
## Trechos citados

Com o que os [trechos citados](editor.md#excerpts) de um corte são comparados, no editor e nas revisões:

- **Avisar quando um for mais longo que**: começa em 15 segundos, de 5 a 120 em passos de 5.
- **Avisar quando for mostrado de um arquivo mais de**: começa em 10% dele, de 5% a 50% em passos de 5. Todos os trechos de um arquivo contam juntos.
- **Avisar quando o comentário for menos que esta parte do tempo dos trechos**: começa em 100%, de 50% a 300% em passos de 50. É quanto a sua narração fala sobre eles ou a até 10 segundos deles.

Deixe um em branco para ficar **Sem limite**.

<a id="variety"></a>
## Aviso de variedade

O [aviso de variedade](uploading.md#variety) diz quando um vídeo repete a maior parte do que os últimos vídeos do canal fazem. Dois números decidem isso:

- **Avisar acima de**: a parte das coisas comparadas que precisa se repetir, de 50% a 90% em passos de 5. Começa em 75%.
- **Comparar com**: quantos dos últimos vídeos do canal entram na comparação, de 3 a 10. Começa em 5. Um canal com menos vídeos feitos não mostra aviso.

<a id="pacing"></a>
## Checagem de ritmo

A [checagem de ritmo](editor.md#pacing) lista, no editor e na revisão do render, onde a imagem fica igual por mais tempo do que um limite. Cada formato tem o seu, de 2 a 30 segundos:

- **Em um Short, listar acima de**: começa em 5 segundos.
- **Em um vídeo longo, listar acima de**: começa em 10 segundos.

Um vídeo que usa um [estilo aprendido](styles.md) com arquivos de referência medidos segue a mediana dos planos desses arquivos.
