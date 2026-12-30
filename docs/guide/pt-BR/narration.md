---
id: narration
title: Narração
group: production
place: videos/narration
tour: narration
---

# Narração

A narração é o roteiro lido em voz alta pelo narrador do projeto, com o tempo de cada palavra, para que cenas, legendas e cortes se alinhem a ela. Ela fica na etapa [Narração](bardo:go/videos/narration) de um projeto. [Mostre a etapa para mim](bardo:tour/narration).

Um ⓘ continua ao lado dos botões que custam dinheiro (**Gerar narração**, **Importar gravação**, **Importar captura**). Como funcionam as palavras do player e para que servem as notas de entrega do estilo são frases do menu de ajuda, atrás do **?** do cabeçalho, enquanto estão na tela; o que **Desatualizada** quer dizer aparece numa linha embaixo desse estado.

<a id="generate"></a>
## Gerar a narração

**Gerar narração** faz o provedor da voz ler o roteiro atual com a voz e os presets de geração do narrador ([Narradores](personas.md#presets)). A ElevenLabs cobra por caractere, o mesmo com qualquer um dos seus [modelos](ai-providers.md#narration-model). Com uma voz do Google, cada parte são duas chamadas na sua chave do Gemini: o Gemini lê, e o Gemini Transcribe escuta de volta para cada palavra ganhar o seu tempo nas legendas; uma parte cujas palavras ouvidas não seguem o roteiro de perto o bastante falha, e as duas chamadas ficam em Custos. O ⓘ ao lado do botão diz quantos caracteres o roteiro tem, e o botão quanto isso custa. Num anúncio, uma linha acima do botão avisa quando o roteiro diz coisas que nenhuma afirmação do briefing sustenta, ou quando não foi conferido como está agora ([A checagem de afirmações](script.md#claims)); é um lembrete e não segura nada. Num vídeo cujo [dossiê](dossier.md) tem uma entrada confirmada, uma linha diz do mesmo jeito quantos pontos a [checagem do dossiê](script.md#dossier-check) aponta, ou que o roteiro não foi conferido com o dossiê como o roteiro e o dossiê estão agora. Quando não há com o que conferir o roteiro, porque o vídeo não tem dossiê ou nenhuma entrada dele está confirmada, uma linha diz que nenhuma checagem leu o que o roteiro afirma, com um link para a etapa [Dossiê](dossier.md); um vídeo marcado só como ficção, que não afirma nada sobre o mundo, não tem essa linha. E um roteiro [bem abaixo ou acima](script.md#runs) do que o vídeo busca também ganha um aviso aqui, antes de você pagar; depois que uma narração desse roteiro é gravada, vale a duração real dela. A geração roda como tarefa; é preciso a chave do provedor da voz, ElevenLabs ou Gemini ([Suas chaves de API](api-keys.md#providers)).

O botão espera até haver um roteiro e um narrador cuja voz o provedor ainda lista. Se a voz do narrador nunca foi verificada ou não está lá, a etapa avisa; resolva em [Narradores](personas.md#voice) ou escolha outro [narrador](projects.md#narrator). Sem narrador, nem no vídeo nem no canal dele, **Escolher um narrador** toma o lugar do botão e abre as configurações do vídeo nessa escolha.

<a id="play"></a>
## Ouvir a narração

O botão de tocar toca a narração e destaca cada palavra enquanto é falada; as palavras rolam junto, a não ser que você as tenha rolado para outro lugar. Clique numa palavra para tocar a partir dela.

Ao lado do botão fica a onda da narração: onde a voz é forte, onde há pausa e quanto já tocou. Clique nela, ou arraste por ela, para ir a um momento; se estava tocando, continua tocando. Com o teclado na onda (Tab), Espaço toca e pausa, as setas andam 5 segundos, e Home e End vão para as pontas. Na primeira vez que uma narração é aberta o Bardo faz a onda dela, o que leva um instante; até lá, uma linha simples funciona do mesmo jeito.

Só uma coisa toca por vez no Bardo: quando uma amostra de voz, uma faixa ou uma prévia começa, a narração pausa, e vice-versa.

**Detalhes** diz qual voz e modelo leram, quanto custou, a duração e quando foi feita.

Uma narração feita enquanto o Bardo [adiantava](run-ahead.md#unseen) o vídeo traz **Não visto** ao lado do título, com **Marcar como visto**.

Enquanto o vídeo não tem música, uma linha sob as etapas diz que já dá para compor uma faixa com a duração da narração, com **Ir para a música** até o cartão dela na etapa [Roteiro](script.md#generated-music).

<a id="check"></a>
## Comparar com o roteiro

O cartão **Revisão da narração**, sob o player ([mostrar](bardo:show/videos/narration#narration-check)), compara o que se ouve com o roteiro, palavra por palavra, e lista o que foi pulado, repetido ou dito de outro jeito, cada nota com o tempo e **Tocar daqui**. Cada nota aberta é também uma marca sobre a [onda](#play), no momento dela: cheia para uma nota séria, vazada para uma leve. Escolha uma marca para ouvir a partir dali e ver a nota; a onda fica no topo enquanto as notas rolam, com a próxima marca à mão. Com uma voz do Google nada é enviado; com as outras, o botão diz o preço. [Revisões por IA do seu trabalho](ai-reviews.md#narration) diz o que ela encontra e o que deixa de fora.

<a id="delivery-notes"></a>
## Notas de entrega do estilo

Quando o [estilo aprendido](projects.md#learned-style) do vídeo tem a seção Narração em uso, a etapa mostra esse texto como **Notas de entrega do estilo**. É texto para ler ao lado dos [presets](personas.md#presets) do narrador: o Bardo não aplica nada a um narrador e não escolhe voz.

<a id="stale"></a>
## Desatualizada

Quando o roteiro é salvo ou substituído depois que a narração foi feita, a narração fica marcada como **Desatualizada**: as palavras não batem mais. **Gere de novo**, ou importe uma nova gravação, para que batam. As cenas planejadas sobre uma narração anterior passam a aparecer como desatualizadas também ([Cenas](scenes.md#fit)).

<a id="replace"></a>
## Fazer a narração de novo

Uma nova narração, seja gerada, importada ou vinda de uma captura, substitui a atual. As cenas ficam nos tempos da narração, então, quando elas já têm imagens ou clipes, o Bardo pergunta antes e diz quantos são. Se o roteiro não mudou desde que as cenas foram planejadas, **Ajustar à narração**, na etapa Cenas, mantém tudo depois ([Cenas](scenes.md#fit)); se mudou, as cenas precisam ser planejadas de novo e essas imagens e clipes se perdem ([Cenas](scenes.md#replan)). A pergunta diz qual dos dois é o caso.

Enquanto cenas, imagens ou clipes estão sendo feitos para o projeto, uma nova narração espera por eles: deixe terminarem, ou cancele no [painel Tarefas](jobs.md).

<a id="import"></a>
## Importar uma gravação

Gravou o roteiro você mesmo? **Importar gravação** ([mostrar](bardo:show/videos/narration#narration-import)) aceita um arquivo MP3 ou WAV sem compressão de até 500 MB. O Bardo mostra o nome, a duração e quanto custa marcar o tempo das palavras, e **Usar esta gravação** faz a ElevenLabs marcar o tempo de cada palavra conforme o roteiro atual, cobrado por hora de áudio. Ela substitui a narração atual quando o tempo das palavras fica pronto. Leia o roteiro como está escrito, para que o tempo bata.

<a id="capture"></a>
## Importar uma captura

Você se gravou lendo o roteiro diante da câmera? **Importar captura** recebe o vídeo: a fala vira a narração, na voz do narrador ou na sua, e a gravação é dividida em tomadas na etapa [Captura](bardo:go/videos/capture). Veja [Captura de atuação](capture.md).
