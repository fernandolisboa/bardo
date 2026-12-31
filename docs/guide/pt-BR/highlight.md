---
id: highlight
title: Corte: um vídeo tirado de outro mais longo
group: production
place: videos/highlight
tour: highlight
---

# Corte: um vídeo tirado de outro mais longo

Um corte que virou vídeo é um vídeo comum com um caminho curto: **Corte**, **Edição**, **Render** e **Publicação**. Não há roteiro, narração nem cena para fazer, porque a imagem e a voz são do vídeo de origem. Esta primeira etapa diz de onde o vídeo foi cortado, como o corte está indo, o que o seu canal diz em volta dele, como ele soa e a quem ele dá crédito. Criar um começa em [Cortes](highlights.md#make). A etapa fica em [Corte](bardo:go/videos/highlight); enquanto outro tipo de vídeo está aberto, esse link abre o seu corte mais novo. [Mostre a etapa para mim](bardo:tour/highlight).

<a id="cut"></a>
## O trecho cortado

O primeiro cartão traz o vídeo de origem, o trecho dele que este vídeo é e o que é dito ali. O trecho é cortado no seu computador para um arquivo do próprio vídeo, com alguns segundos de sobra em cada ponta, e isso não custa nada.

- **Parar** interrompe o corte. **Cortar de novo** continua de onde estava: o que já foi ouvido para as legendas fica guardado e não é pago outra vez.
- Quando o arquivo do vídeo de origem não está mais onde estava, o cartão avisa. Encontre o arquivo no vídeo de origem com **Localizar…** e clique em **Cortar de novo**.
- Um vídeo [criado junto com outros](highlights.md#batch) que não pôde continuar diz por quê aqui, e **Tentar de novo** segue de onde ele parou.
- **Abrir o vídeo de origem** volta para ele em Cortes.

Depois de cortado, o vídeo não precisa do vídeo de origem nem do arquivo dele. Remova o vídeo de origem, mude o arquivo de lugar ou apague: o vídeo continua funcionando.

Se o vídeo de origem for removido antes de o corte terminar, não sobra de onde cortar: exclua o vídeo, ou adicione a origem de novo e crie outro.

**Abrir no editor** é o próximo passo, e **Ir para o render** usa o corte como está. Numa janela estreita os dois ficam no pé da página, à vista enquanto ela rola. O [editor](editor.md) abre em uma montagem vertical que já traz a voz, com legendas no estilo do canal quando o que é dito foi lido. Ali você apara, enquadra, coloca títulos e música como em qualquer vídeo. A aba **Texto e ritmo** coloca uma frase de abertura, uma barra de progresso, a marca do canal ou um cartão final, cobre palavras e tira pausas longas e vícios de fala ([o que cada opção faz](highlights.md#touches)). O cartão diz quais estão ligadas.

<a id="video"></a>
## Assistir

Depois de cortado, o vídeo toca aqui como está agora, no formato da edição ([mostrar](bardo:show/videos/highlight#highlight-video)). Ele fica ao lado dos cartões, ou no alto, ao lado do primeiro, numa janela estreita, e acompanha o que você muda neles: o som, o idioma das legendas, a abertura e o encerramento, o crédito na tela, o cartão no fim que você pediu. Nada é renderizado para tocar. **Abrir no editor** abre o editor no mesmo ponto.

<a id="who-speaks"></a>
## Quem fala

Com o trecho cortado, o Bardo procura os rostos nele e quem está falando, para o quadro vertical ficar nessa pessoa em cada plano. Isso roda no seu computador e não custa nada. É no editor que você [muda um plano](editor.md#who-speaks).

- Quando nenhum rosto é encontrado, o quadro fica no centro.
- **Parar** deixa o vídeo pronto, com o quadro no centro. **Procurar quem fala** começa a busca de novo. O mesmo botão aparece quando a busca falhou, e nos vídeos feitos antes de o Bardo fazer isso.

<a id="narrated"></a>
## A abertura e o fechamento narrados

O cartão **Abertura e fechamento narrados** faz o seu narrador dizer uma ou duas frases **Antes do corte** e **Depois do corte**. [O que o seu canal acrescenta](highlights.md#narrated) diz o que cada escolha faz e o que as redes pedem de vídeos reaproveitados.

- Clique em **Escrever…**, escolha **Contexto**, **Uma pergunta** ou **A opinião do canal** e clique em **Escrever**; ou clique em **Digitar eu mesmo**. Um texto tem até 320 caracteres.
- O que foi escrito espera em **O que o narrador diz**. A linha embaixo diz em que ele se apoia: a frase do corte, ou que é a opinião do canal. Quando ele cita algo que o corte não diz, o Bardo avisa. Confira, ou mude o texto e clique em **Salvar o texto**.
- **Ler em voz alta** manda o narrador ler, depois de mostrar quem lê e quanto custa. A montagem passa a começar ou a terminar com isso, com as legendas.
- Mude o texto e o vídeo continua tocando o antigo até você clicar em **Ler de novo**. **Escrever de novo** pede outro texto, que também espera por você.
- **Imagem por trás** muda de graça. Outro **Narrador** precisa de uma nova leitura, e até lá o cartão diz quem o vídeo ainda toca.
- **Remover** tira o texto e o som dele, e o vídeo fica como era sem os dois. Ele pergunta antes quando o texto já foi lido, porque ler de novo é pago outra vez. No [editor](editor.md) ele é um clipe só, que se move inteiro. Quando você o tira de lá, o cartão oferece **Pôr de volta**.

A trilha toca por baixo do narrador também, e abaixa como em qualquer voz. O vídeo muda, então um arquivo já renderizado fica desatualizado até você renderizar de novo.

<a id="sound"></a>
## O som

O cartão **Som** limpa a voz, a diz na voz de um narrador ou a dubla em outro idioma, e coloca uma trilha por baixo. [Voz e trilha](highlights.md#sound) diz o que cada opção faz, e [Outro idioma](highlights.md#languages), o que é uma dublagem.

- Escolha em **Voz**. O cartão diz quanto som vai para a ElevenLabs e quanto custa, e o botão logo abaixo começa. **Parar** guarda o que já foi pago, então tentar de novo não paga duas vezes. Quando uma voz não foi feita, o cartão diz qual, diz o motivo e deixa as escolhas prontas para tentar de novo.
- **Vozes prontas** guarda cada voz que este vídeo já teve, com a que foi gravada. **Usar** volta para qualquer uma na hora, de graça. A montagem e as legendas não saem do lugar.
- Quando você alonga a montagem no editor depois de trocar a voz, a parte nova toca como foi gravada. Embaixo da voz em uso, o cartão diz quanto falta e quanto custa, e **Fazer o resto** manda só isso.
- **Trilha** coloca uma, troca ou tira. A música que você colocou no editor fica.

A voz ou a trilha muda o arquivo, então um já renderizado fica desatualizado até você renderizar de novo.

<a id="languages"></a>
## Legendas em outro idioma

Este cartão mostra as legendas como faladas, **Traduzidas** ou **As duas**, uma em cima da outra.

- Escolha o idioma e como as legendas aparecem. Isso é de graça e vale na hora. Uma frase ainda não traduzida aparece como falada.
- O cartão conta as frases por traduzir e diz quanto custa. **Traduzir as legendas** manda só essas. Se depois você alongar a montagem, só as frases novas são enviadas.
- Com **Traduzidas**, a [frase de abertura na tela](highlights.md#touches) também é traduzida, e o cartão avisa quando só falta ela.
- Corrija uma linha no [editor](editor.md#captions). O que você digitou nunca é trocado.
- Com uma [dublagem](highlights.md#languages) em uso, as legendas no idioma dela vêm junto, e não há nada para traduzir além de uma frase de abertura.

Quando ninguém fala, ou a montagem está sem legendas, o cartão avisa.

<a id="credit"></a>
## O crédito

**Mesmo crédito do vídeo de origem** começa ligado: o vídeo dá crédito a quem o vídeo de origem dá, e uma correção feita lá chega a todos os vídeos que o seguem. Desligue para dar a este vídeo um crédito só dele, com autor, título e endereço. A partir daí, mudanças no vídeo de origem não chegam mais a ele.

Quando o vídeo de origem é removido, o vídeo fica com o último crédito que tinha.

Um crédito que muda marca o que levava o antigo. Um arquivo com o crédito sobre a imagem fica desatualizado até você renderizar de novo, e um post exportado, até você exportar de novo.

Sem crédito, o vídeo funciona como qualquer outro: nada aparece e nada espera por ele.

<a id="places"></a>
## Onde o crédito aparece

Cada lugar tem a própria chave, e todas podem ficar desligadas.

- **No texto do post**: o crédito vai no fim do texto, com o título e o endereço. No TikTok e no Kick não há espaço para ele ali, nem em um post longo no X.
- **Sobre a imagem**: o nome do autor perto do topo, nos **5 primeiros segundos** ou no **Vídeo todo**, ou **Não**. A prévia do editor mostra como o arquivo vai ficar.
- **Em um cartão no fim**: um cartão no fim do vídeo. Começa desligado. TikTok e Kick ficam sem ele enquanto o crédito está sobre a imagem.

As mídias que você coloca no vídeo a partir de um [banco de mídia](media-banks.md) mantêm as próprias regras de crédito: estas chaves são só para o vídeo de origem.

<a id="posts"></a>
## Os posts

A [Publicação](exporting.md) escreve os posts de um corte a partir do que é dito nele, do título e da frase de abertura, e do título e do autor do vídeo de origem. O modelo é **Metadados de corte**, em [Modelos de prompt](templates.md). Um corte não mostra o número de cenas reaproveitadas, já que ele inteiro vem do vídeo de origem.
