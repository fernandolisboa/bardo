---
id: world
title: Mundo: personagens, lugares e objetos
group: production
place: world
tour: world
---

# Mundo: personagens, lugares e objetos

O **Mundo** guarda o que volta nos seus vídeos: personagens (uma avó que conta as histórias da família, um detetive, um mascote), lugares (a cozinha dela, o escritório do detetive) e objetos (uma moto, um violão, um relógio de bolso). Cada um tem uma aparência fixa, notas que sempre ou nunca valem e uma **imagem de referência** por visual, para que todo vídeo que o escolhe mostre o mesmo rosto, cômodo ou coisa. O mundo do projeto fica em [Mundo](bardo:go/world); o que qualquer projeto pode escolher fica na [aba Mundo da biblioteca global](bardo:go/library/world). Escrever e editar não custa nada; desenhar uma imagem é pago e mostra o custo antes. [Mostre a tela para mim](bardo:tour/world).

<a id="kinds"></a>
## Personagens, lugares e objetos

A tela tem uma aba para cada: **Personagens**, **Lugares** e **Objetos**. Eles compartilham o mesmo formulário (nome, aparência, notas) e as mesmas imagens, com estas diferenças:

- Um **personagem** é sempre uma pessoa original, nunca uma real. As imagens dele são retratos, e ele lista seus [pertences](#belongings).
- Um **lugar** é onde as cenas acontecem. A aparência dele se chama **Descrição** (disposição, luz, materiais) e as imagens são largas, no formato de um quadro paisagem. Uma cena que acontece em um lugar escolhido é desenhada com a imagem dele.
- Um **objeto** é algo que as cenas mostram. Ele pode [pertencer a um personagem](#belongings). Uma cena que mostra um objeto escolhido é desenhada com a imagem dele quando há uma no visual do vídeo, ou a partir da descrição, se não houver.

O nome é único por tipo: um lugar e um objeto podem se chamar *Da Rosa*.

<a id="characters"></a>
## Seus personagens

A lista guarda os itens da aba aberta, do projeto aberto (ou da biblioteca global, na aba dela). **Novo personagem**, **Novo lugar** ou **Novo objeto** abre um formulário vazio; escolher um item o abre para edição, com o nome dele no título e quantos vídeos o usam logo abaixo, e as [imagens de referência](#pictures) primeiro. Os arquivados ficam escondidos até você marcar **Mostrar arquivados**, no menu **⋯** do cabeçalho. O nome de um item é único entre os itens do mesmo tipo e do mesmo dono, arquivados incluídos, sem diferenciar maiúsculas: um projeto e a biblioteca global podem ter, cada um, uma Rosa.

<a id="appearance"></a>
## Aparência e notas

- **Nome** (obrigatório): no máximo 60 caracteres. O plano de cenas chama o personagem por esse nome.
- **Aparência** (obrigatória): rosto, cabelo, porte e roupas, no máximo 1.500 caracteres. Toda imagem de referência é desenhada a partir deste texto, e o plano de cenas o copia como está para o elenco.
- **Sempre** e **Nunca**: o que sempre vale (carrega um guarda-chuva vermelho) e o que nunca acontece (nunca fala em cena), no máximo 1.000 caracteres cada. O planejador de cenas as lê em todo vídeo que escolhe o personagem.

Os mesmos campos valem para lugares e objetos. Uma nova **aparência** descarta as imagens de referência do item em todos os visuais e os retratos dos vídeos que o mostram, porque deixam de corresponder. Antes de salvar, o Bardo diz quais visuais e quantos vídeos: **Salvar e descartar** confirma. Cada imagem é desenhada de novo, e paga de novo, na próxima vez em que for preciso. Um novo nome ou novas notas mantêm as imagens. As [folhas de poses](#poses) continuam em uso, mude o que mudar.

<a id="belongings"></a>
## Pertences

Um objeto pode pertencer a um personagem: no objeto, **Pertence a** indica o personagem, ou **Ninguém**. Isso é salvo assim que você escolhe. O objeto de um projeto pode pertencer a um personagem do projeto ou da biblioteca global; um objeto global, só a um personagem global. O formulário do personagem lista os **Pertences** dele, e o planejador de cenas os lê junto com o personagem.

Em [Quem aparece](scenes.md#who-appears), escolher um personagem oferece primeiro os pertences dele, em **Pertences dos personagens escolhidos**. Um pertence nunca é escolhido sozinho: você adiciona os que este vídeo mostra.

<a id="pictures"></a>
## Imagens de referência

Uma imagem de referência é o retrato do personagem, ou a imagem do lugar ou do objeto, em um **visual**: um estilo do catálogo (foto, desenho animado, mangá e assim por diante), **as notas de um canal**, identificadas pelo canal e pelo texto das notas de estética dele, ou o [visual aprendido](styles.md#learned-look) de um estilo aprendido, identificado pelo texto da linha de renderização dele. Cada imagem tem seu próprio registro de como foi feita (provedor, modelo, prompt, quando, e se um vídeo a desenhou, você a desenhou aqui, a salvou do elenco de um vídeo ou a importou), e fica na pasta `World` do projeto, ou em `Global\World` dentro da pasta base para a biblioteca global. Elas vêm primeiro num item salvo, acima do nome e da aparência, ou ao lado deles numa janela larga o bastante para duas colunas. Acima deles aparece uma linha de imagens, com todas as que aguardam revisão; **Mostrar todas** abre o resto.

- **Antes da primeira cena que precisa dela**: um vídeo que mostra o personagem em um visual sem imagem desenha uma antes dessa cena, como faz com qualquer [pessoa que volta](scenes.md#cast), paga nesse vídeo. A imagem então fica guardada no mundo.
- **Sob demanda**: escolha um visual e clique em **Desenhar imagem**, que diz o preço. A nova imagem aguarda revisão: **Manter** faz dela a que os vídeos nesse visual usam, no lugar da anterior, e **Descartar** a joga fora. Ela é paga no projeto do personagem; a de um personagem global, em nenhum projeto.

<a id="import"></a>
## Importar uma imagem

A imagem de um lugar ou de um objeto também pode ser **importada**: escolha o visual, clique em **Importar imagem…**, confirme que pode usar a imagem nos seus vídeos e que ela não mostra nenhuma pessoa real, e então em **Escolher imagem…** (PNG, JPEG ou WebP, dentro dos limites de uma [imagem de produto](products.md#pictures)). Ela vira na hora a imagem mantida desse visual, no lugar da que estiver lá, e guarda sua confirmação com a data. Importar não custa nada. O retrato de um personagem não pode ser importado.

<a id="reuse"></a>
## Reaproveitar uma imagem

Todo vídeo seguinte no mesmo visual recebe a imagem mantida de graça: a estimativa não a conta e nenhuma chamada paga é feita. Outras notas em um canal são outro visual, então desenham uma nova imagem. Excluir o vídeo que desenhou a imagem primeiro mantém a imagem. **Remover** descarta uma imagem mantida; o próximo vídeo nesse visual desenha uma nova.

<a id="poses"></a>
## Folha de poses

Um personagem também pode ter uma **folha de poses**: a mesma pessoa desenhada em algumas poses com fundo transparente, algumas de boca aberta. Ela é feita para as [cenas compostas](scenes.md#composed), para um personagem seu aparecer nelas com o mesmo rosto de uma cena para outra. O design **Personagem** [a mostra](scenes.md#composed-character), trocando de pose nas palavras que você escolhe, de graça, e o plano de cenas [pode propô-la](scenes.md#composed-proposed) quando há duas poses em uso e o personagem está em **Quem aparece**. Há uma folha por visual, escolhido em **Visual**, abaixo do formulário de um personagem salvo, ou abaixo das imagens de referência dele numa janela larga o bastante para duas colunas.

Uma folha é desenhada em três passos. Cada botão mostra o preço antes, e cada imagem espera por você: **Manter** a coloca em uso, **Descartar** a joga fora.

1. **Primeira pose**: em repouso, dos joelhos para cima. É desenhada a partir da aparência do personagem, e da imagem mantida nesse visual quando há uma. Todas as outras imagens copiam o rosto dela, então ela é desenhada sozinha.
2. **Poses**: o Bardo oferece explicando, apontando, pensando, com surpresa e com dúvida, e já marca as três mais úteis. **Descrever uma pose…** adiciona uma sua, com nome (40 caracteres) e gesto (300 caracteres). Uma folha comporta até 12 poses.
3. **Bocas**: entreaberta, bem aberta e arredondada, para cada pose que deve falar. As duas primeiras bastam. Uma pose sem bocas fica em silêncio. As bocas só foram testadas em rostos virados para quem assiste, e o passo avisa quando uma pose marcada pode olhar para o lado.

<a id="poses-review"></a>
## Revisar e refazer poses

Enquanto uma pose espera por você, uma linha abaixo do nome do personagem diz isso (*1 pose esperando por você*), com um botão por pose. O botão da que espera há mais tempo é o principal da tela: ele leva à imagem, onde estão **Manter** e **Descartar**.

Escolha uma pose para vê-la grande. Ela abre na primeira boca que espera por você. Escolha outra para vê-la parada, ou **Ver falando** para vê-las em movimento.

- **A revisar**, **Em uso**: uma imagem que espera por você, e a que a folha guarda. **Manter as … sem ressalvas** mantém em um clique as imagens que esperam sem nenhum aviso e não substituem nada.
- Os **avisos** dizem onde olhar e não travam nada: uma pose de tamanho diferente da primeira, uma pose desenhada de uma primeira pose anterior e uma boca cuja mudança não ficou em um só ponto claro.
- **Recusada**: o provedor não quis desenhar, o que acontece ao acaso com pedidos inofensivos. **Tentar de novo** costuma passar.
- **Sem resposta**: a imagem pode ter sido desenhada e cobrada, mas nunca chegou. O Bardo nunca pede de novo sozinho.
- **Mantê-la compõe n cenas de novo**: as cenas compostas que mostram a imagem em uso passam a mostrar a nova, de graça. Um vídeo publicado ou exportado fica com o que saiu.
- **Desenhar de novo…** coloca outra imagem ao lado da que está em uso, e você escolhe. Uma boca é um recorte daquela pose exata, então trocar uma pose descarta as bocas dela; o Bardo diz quanto custa desenhá-las de novo antes de você pagar pela pose. Trocada a primeira pose, as outras ficam, marcadas, e **Desenhá-las de novo** as refaz.
- **Remover…** tira uma pose com as bocas dela, ou só uma boca. A primeira pose só sai com a folha inteira. Enquanto uma cena composta de um vídeo não arquivado mostra o que você quer remover, o Bardo recusa e cita os vídeos.

Se você cancelar um passo, ou ele falhar no meio, o que foi desenhado fica: começar de novo desenha só o que falta. Tudo é pago no projeto do personagem, em **Folha de poses** nos [Custos](costs.md).

<a id="poses-model"></a>
## O modelo de uma folha de poses

As poses precisam de fundo transparente, que só alguns modelos de imagem entregam. **Modelo** lista os que o Bardo oferece enquanto nenhuma primeira pose está em uso; a primeira pose que você mantiver define o modelo da folha inteira, já que outro desenharia outro rosto.

- **Nano Banana 3**, do Google, na sua [chave do Gemini](get-api-keys.md#gemini), é por onde toda folha começa. Ele foi testado com vários personagens e manteve o rosto, as roupas e o tamanho de uma pose para outra.
- **GPT Image 2.6 Sunburst** e **Flare**, da OpenAI, na qualidade padrão, na sua [chave da OpenAI](get-api-keys.md#openai). Os dois vêm marcados *ainda não comparado*: ninguém os comparou com o primeiro em manter um personagem igual. Olhe bem a primeira pose e mais uma antes de desenhar o resto. A marca continua ao lado de **Desenhada com** depois que a pose está em uso.

O preço ao lado de cada botão acompanha o modelo. Para trocar o modelo de uma folha em uso, remova a folha. O [modelo de imagem](ai-providers.md#pictures) que desenha todo o resto continua como você escolheu, e a seção avisa quando o Bardo não oferece esse para poses. Se o modelo de uma folha deixar de ser oferecido, a folha continua em uso, e adicionar algo a ela pede outra primeira pose.

Editar a **aparência** deixa as folhas em uso, marcadas como desenhadas de uma descrição anterior. Cópias, pacotes de projeto e backups as levam; uma cópia vinculada mostra as do original e não desenha nenhuma. Um arquivo de item (`.bardo-item`) as deixa de fora, porque as imagens são grandes demais para ele.

<a id="archive"></a>
## Duplicar, arquivar e excluir

Eles ficam no menu **⋯** do item, ao lado do título; **Salvar** fica no pé do formulário e acende enquanto o formulário tem alterações. Enquanto está apagado, a linha ao lado diz por quê (numa janela estreita, a dica do botão): nada mudou, ou falta o nome ou a aparência.

- **Duplicar** copia os campos, as imagens mantidas e as [poses](#poses) mantidas com um novo nome.
- **Arquivar** esconde o item de [Quem aparece](scenes.md#who-appears); os vídeos que já o escolheram continuam com ele. **Restaurar** o traz de volta.
- **Excluir** remove o item com suas imagens e folhas de poses. É recusado enquanto um vídeo em andamento o usa, e a mensagem cita esses vídeos: arquive o item, ou arquive ou exclua esses vídeos antes. Os vídeos que o mostraram mantêm suas imagens; a pessoa do elenco ou o lugar passa a ser do próprio vídeo, e os objetos de um personagem excluído deixam de pertencer a ele.

<a id="sharing"></a>
## Compartilhar com outros projetos

No menu **⋯** do item, ao lado do título, as ações de compartilhamento marcam um item como **Compartilhável** para seus outros projetos, exportam uma cópia para um deles, tornam o item global ou o salvam em arquivo; **Importar de outro projeto** e **Abrir arquivo de item…**, no mesmo menu, trazem um para cá. Uma cópia vinculada segue toda mudança do original, e as imagens chegam logo depois. Veja [Compartilhar entre projetos](global-library.md#sharing).

<a id="save"></a>
## Salvar uma pessoa do vídeo no mundo

Uma pessoa do elenco de um vídeo pode virar personagem: na etapa [Cenas](scenes.md#cast), **Salvar em Mundo** a guarda no mundo do projeto e **Salvar na biblioteca global** na biblioteca global, com o retrato dela no visual do vídeo. A pessoa do vídeo passa a ser esse personagem. Um [objeto que volta](scenes.md#props) é salvo do mesmo jeito, como objeto com a imagem dele.

<a id="save-place"></a>
## Salvar um lugar do vídeo no mundo

Um lugar do plano de um vídeo pode virar um lugar do mundo do mesmo jeito: sob o lugar de uma cena, **Salvar em Mundo** ou **Salvar na biblioteca global**. O lugar do plano passa a ser esse lugar (ele mostra **Do mundo**) e fica escolhido para o vídeo. Um lugar do plano não tem imagem própria: a primeira imagem dele é desenhada quando um vídeo precisar.

<a id="save-dossier"></a>
## Salvar a ficção de um dossiê no mundo

Uma pessoa ou um lugar de ficção confirmado do [dossiê](dossier.md#save-to-the-world) de um vídeo, como um que a bíblia da história inventou, pode virar personagem ou lugar: na entrada dele, **Salvar em Mundo** ou **Salvar na biblioteca global**. O texto vira a aparência ou a descrição, e o vídeo o escolhe enquanto houver espaço para o tipo dele. Uma pessoa real de um dossiê nunca pode, nem uma pessoa de ficção com o nome de uma pessoa real.

<a id="backup"></a>
## Backups e o arquivo de configurações

Os [backups](backup.md) levam os personagens, lugares, objetos e suas imagens, importadas incluídas. O [arquivo de configurações](settings.md) não: ele leva preferências, não o seu trabalho. Excluir um projeto exclui o mundo dele.
