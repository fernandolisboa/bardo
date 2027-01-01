---
id: niche-research
title: Pesquisa de nichos
group: strategy
place: research
tour: research
---

# Pesquisa de nichos

A [Pesquisa](bardo:go/research) mostra o quanto um nicho está concorrido no YouTube e a rapidez com que os vídeos recentes dele ganham visualizações, para você escolher nichos com espaço. Ela lê dados públicos do YouTube com a sua chave da YouTube Data API ([Suas chaves de API](api-keys.md#providers)). [Mostre a tela para mim](bardo:tour/research).

<a id="market"></a>
## Canal e mercado

A pesquisa roda para um canal por vez. O **país-alvo** e o **idioma do conteúdo** do canal definem o mercado: cada busca pede ao YouTube os uploads naquele país e idioma, então o mesmo nicho pode ter notas diferentes para um canal em inglês para os EUA e outro em português para o Brasil. Mude esses dados em [Canais](bardo:go/channels); os resultados de cada mercado ficam separados. Numa janela estreita o canal, os nichos e os botões ficam atrás de **Pesquisar…**, acima dos resultados.

<a id="format"></a>
## Vídeos curtos ou longos

Um nicho cheio de Shorts diz pouco sobre como um vídeo de 10 minutos iria nele, então a pesquisa mede vídeos com mais ou menos a duração dos seus. **Duração dos vídeos** ([mostre para mim](bardo:show/research#research-format)) começa no [formato do canal](channels.md#format):

- **Short** lê uploads de menos de 4 minutos, o filtro do próprio YouTube para vídeos curtos, em que cabe todo Short.
- **Longo** lê uploads de 4 a 20 minutos.

Escolha o outro para ver os resultados dele e pesquisá-lo, com o mesmo custo. Um nicho guarda um resultado de cada, e nenhum substitui o outro. [Ideias](themes-ranking.md#pick) começa no formato do canal, e lê o do formato escolhido lá.

<a id="seeds"></a>
## Nichos ou palavras-chave

Digite um nicho ou palavra-chave por linha, até 20 por pesquisa e 100 caracteres cada. Cada linha vira uma busca no YouTube, então escreva do jeito que o público busca ("mistérios da guerra fria", e não "conteúdo de história"). Linhas que só mudam em maiúsculas ou espaços contam uma vez. A lista da última pesquisa fica guardada com o canal para a próxima vez, e o que você digitou e ainda não pesquisou também fica com ele, enquanto o Bardo está aberto: escolha outro canal ou abra outro projeto, e está lá quando você voltar. Enquanto você está no campo, uma dica embaixo dele diz o mesmo em resumo, com **Mais no guia**; o que as notas de um resultado significam está no menu do botão de ajuda, no alto da tela.

<a id="run"></a>
## Pesquisar, atualizar e buscas do dia

**Pesquisar** começa uma tarefa que consulta os nichos. Cada nicho gasta uma das 100 buscas por dia que o YouTube dá por padrão ao seu projeto do Google Cloud, e o ⓘ ao lado dos botões diz quantas a pesquisa vai usar antes de você começar. O YouTube conta as buscas à parte de todas as outras chamadas, então testar a chave ou ler os números dos seus posts não gasta nenhuma. O Bardo não sabe quantas o projeto já usou hoje; a contagem recomeça à meia-noite do horário do Pacífico.

Cada resultado fica guardado por **7 dias** por nicho, país, idioma e duração dos vídeos. Pesquisar de novo dentro de uma semana reaproveita o resultado e não gasta nenhuma busca; um resultado mais velho que isso avisa no próprio cartão e é buscado de novo na próxima pesquisa. **Atualizar tudo** busca todos os nichos de novo agora, seja qual for a idade, e mostra no próprio botão quantas buscas usa. Quando todos os nichos têm menos de uma semana, **Pesquisar** não mede nada: uma linha abaixo dos botões diz que o Bardo manteve os números e quando o mais antigo foi buscado.

As regras do YouTube deixam o Bardo guardar o que lê por 30 dias, então um resultado é apagado 30 dias depois de buscado; a próxima pesquisa busca de novo ([Política de privacidade](privacy.md#kept)).

A tarefa roda em segundo plano: continue trabalhando, e acompanhe ou cancele em [Tarefas](bardo:go/jobs).

<a id="results"></a>
## Como ler os resultados

Os nichos aparecem pela **oportunidade**, da maior para a menor. Cada cartão mostra três notas de 0 a 100 e os números por trás delas, todos dos uploads dos últimos **30 dias** no mercado, da duração que o cartão diz:

- **Uploads, 30 dias**: quantos vídeos o YouTube estima que foram postados para a busca.
- **Views (mediana)** e **views por dia**: o quanto os uploads recentes mais relevantes (até 50) foram vistos, e com que rapidez.
- **Inscritos (mediana)** e **canais pequenos**: o tamanho dos canais por trás desses uploads, e quantos têm menos de 10.000 inscritos.
- **Buscado**: quando os números foram lidos. Um resultado com mais de 7 dias avisa; atualize para ver números atuais.

Um resultado de uma versão do Bardo que não separava as durações diz que é de **vídeos de qualquer duração**. Ele aparece nos dois formatos até você pesquisar cada um: **Pesquisar** busca o nicho mesmo que esse resultado tenha menos de uma semana.

Um nicho sem uploads no período fica sem notas, porque não há nada para avaliá-lo.

<a id="scores"></a>
## Como as notas são calculadas

Cada número passa por uma escala que cresce por ordens de grandeza (ir de 1.000 para 10.000 uploads conta tanto quanto ir de 10.000 para 100.000), para que nichos enormes não achatem os demais.

- **Concorrência** (quanto maior, mais difícil): 40% vêm de quantos uploads existem, 40% do tamanho dos canais que postam e de quão poucos canais pequenos aparecem, e 20% de quão poucas visualizações cada vídeo recebe.
- **Tendência** (quanto maior, mais em alta): quantas visualizações por dia os uploads recentes ganham.
- **Oportunidade**: a média entre a tendência e o espaço que a concorrência deixa (100 menos a concorrência).

As notas comparam nichos do mesmo mercado e da mesma duração de vídeo. Elas não preveem visualizações; os números dos seus próprios vídeos fazem isso com o tempo, em [Desempenho](performance-metrics.md).

<a id="next"></a>
## Próximo passo

**Sugerir ideias**, no cartão de um nicho, abre [Ideias](bardo:go/themes) com o canal e esse nicho escolhidos. Nada começa sozinho: lá, **Sugerir ideias** pede ideias de vídeo ao modelo de texto, e o motor de decisão as ranqueia para o seu canal. Veja [Ideias e ranqueamento](themes-ranking.md). Quando todos os nichos da lista têm números de menos de uma semana, ele fica em destaque no melhor deles, porque pesquisar de novo não traria nada.
