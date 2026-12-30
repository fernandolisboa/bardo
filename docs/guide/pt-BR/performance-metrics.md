---
id: performance-metrics
title: Desempenho e métricas
group: strategy
place: performance
tour: performance
---

# Desempenho e métricas

O [Desempenho](bardo:go/performance) acompanha como se saem as publicações de um canal: visualizações, curtidas, comentários e, quando a rede informa, tempo de exibição, retenção e receita. Esses números também ensinam ao [ranqueamento de ideias](themes-ranking.md#reasons) o que funciona no seu canal. [Mostre a tela para mim](bardo:tour/performance).

<a id="channel"></a>
## Um canal por vez

Escolha o canal no cabeçalho. Os números dele somam os dados mais recentes de todas as publicações vinculadas: visualizações, curtidas e comentários (e compartilhamentos, quando o Instagram ou o TikTok informam), além da quantidade de publicações. Quando a conta do YouTube do canal está conectada em [Contas](bardo:go/accounts), **visualizações engajadas**, **tempo de exibição** e **receita estimada** passam à frente.

<a id="chart"></a>
## O gráfico das visualizações

O gráfico, sob os números do canal, acompanha as visualizações dele da primeira sincronização à última, na largura do cartão, e começa depois de quatro sincronizações; antes disso, o cartão lista os números e quanto mudaram. Ele conta a partir do zero, o número no topo da escala é a maior leitura, e as datas embaixo são as da primeira e da última. Acima dele ficam as visualizações e o momento da última leitura: aponte para outra leitura para ver os dela, ou chegue ao gráfico com **Tab** e ande com **←** e **→** (**Home** e **End** vão para as pontas). Uma publicação lida quatro vezes ou mais tem o mesmo gráfico entre os números dela.

<a id="posts"></a>
## Publicações vinculadas

A lista tem cada publicação vinculada a um projeto do canal, com a imagem do vídeo, a rede, quando foi ao ar e as visualizações, sobre uma barra que as compara com as da publicação mais vista. **Mais recentes** e **Mais vistas** ordenam a lista. São as visualizações que toda rede conta; as engajadas de uma publicação do YouTube ficam nos números dela. Uma publicação marcada como **Não encontrado** não apareceu na última sincronização (foi removida ou ficou privada); os números dela ficam como estavam. Uma publicação que o Bardo enviou também mostra como foi o envio (ainda em processamento, enviada ao TikTok como rascunho, interrompida), e uma linha embaixo desse estado diz o que ele significa e o que fazer a seguir, com **Mais no guia**. A mesma linha diz por que uma publicação aparece como **Não encontrado**.

<a id="numbers"></a>
## Os números de uma publicação

Escolha uma publicação, com um clique ou com ↑ e ↓ na lista, para abri-la ao lado da lista, sob os números e o gráfico do canal: quando foi publicada, o link, os números, quanto cada um mudou desde a sincronização anterior e o histórico ao longo das sincronizações. A origem depende da rede:

- **YouTube**: visualizações, curtidas e comentários públicos, lidos com a sua chave da YouTube Data API. Com a conta do YouTube do canal conectada, o YouTube Analytics acrescenta visualizações engajadas (as que passam dos primeiros segundos), tempo de exibição, duração média, retenção do público e receita estimada com RPM e CPM. Esses dados chegam com 2 a 3 dias de atraso.
- **Instagram** e **TikTok**: os números da publicação, depois que a conta do canal nessa rede está conectada; sem ela, não há contagem pública para ler.
- **X** e **Kick**: o Bardo guarda o link e não lê números.

O que um número significa (visualizações engajadas, alcance, interações, RPM, CPM e CPM por reprodução, **Não monetizado**, um número que aparece como **Ocultos** ou **—**, a curva de retenção e as quedas dela) é uma frase do menu de ajuda, atrás do **?** do cabeçalho, enquanto a publicação mostra esse número; o menu também diz o que uma sincronização lê. A etapa Publicar de um vídeo diz o mesmo da publicação vinculada.

<a id="drops"></a>
## Onde o público sai

Uma publicação do YouTube com curva de retenção também lista **Onde o público sai**: as quedas mais íngremes da curva, onde o público sai pelo menos duas vezes mais rápido que a média daquele vídeo, no máximo as cinco maiores, e as barras de cada queda ficam destacadas na curva. Cada queda mostra o tempo no vídeo, quanto do público sai ali e, enquanto o corte do projeto ainda toca como foi renderizado, a cena exibida e a frase falada. **Mostrar no editor** abre o [editor](editor.md#retention) do projeto com a curva sobre o corte e o cursor de reprodução nessa queda. Quando o corte mudou desde o render, a lista avisa e mantém os tempos do vídeo publicado. As quedas são calculadas a partir da curva a cada vez e nunca ficam guardadas.

<a id="sync"></a>
## Sincronização

**Sincronizar agora** lê os números mais recentes de cada publicação vinculada, como tarefa, e a linha ao lado diz quando foi a última sincronização. Os números públicos do YouTube custam uma unidade de cota a cada 50 publicações. O Bardo também sincroniza sozinho quando abre, se a última verificação passou do tempo definido em [Configurações › Métricas](bardo:go/settings/metrics) (6 horas, a não ser que você mude, ou nunca).

<a id="link"></a>
## Vincular e desvincular uma publicação

As publicações são vinculadas na etapa [Publicação](bardo:go/videos/publish) de um projeto. Um vídeo que o Bardo envia se vincula sozinho. Para um arquivo exportado, poste à mão e depois cole o link da publicação em **Marcar como publicado**; o Bardo confere se o link é de uma publicação naquela rede. **Desvincular** tira a publicação e os números dela do Bardo; a publicação continua na rede.

<a id="ranking"></a>
## Como os seus números ranqueiam ideias

As visualizações de cada publicação sete dias depois de ir ao ar, a **primeira semana**, são o que o ranqueamento de ideias compara. O Bardo lê esse número das sincronizações em torno do sétimo dia, ou projeta a partir dos primeiros dias. Quando um vídeo publicado tem dois dias e foi sincronizado, o desempenho passado entra no ranqueamento das novas ideias em [Ideias](themes-ranking.md#reasons), e as ideias ranqueadas antes podem ser ranqueadas de novo para incluí-lo. As novas ideias [aprendem com os mesmos vídeos](themes-ranking.md#learning): o pedido diz como cada um foi.
