---
id: settings
title: Configurações
group: reference
place: settings/appearance
tour: appearance
---

# Configurações

[Configurações](bardo:go/settings/appearance) guarda o que o Bardo precisa de você uma única vez, e como ele aparece. Cada configuração pertence ao seu perfil do Bardo e é salva assim que você muda. [Mostre a Aparência](bardo:tour/appearance).

<a id="tabs"></a>
## Os lugares das Configurações

As Configurações são uma lista de lugares em cinco grupos, no lado da tela, e o lugar que você escolhe ao lado dela. ↑ e ↓ andam na lista, e Enter ou Tab entra no lugar.

**Geral**

- **Aparência**: o estilo da interface, o modo e os temas, o destaque, a densidade, o tamanho da interface, a barra lateral, a tela inicial, como as cenas aparecem e onde o chat da cena abre, abaixo. As escolhas que mais se experimentam também ficam a um clique em toda tela, no [botão Aparência](#appearance-button) da barra de título.
- **Idioma e ajuda**: o idioma da interface, o modelo que responde o Pergunte ao Bardo e as dicas. Veja [Idioma e ajuda](language-and-help.md).
- **Armazenamento**: a pasta base, onde os projetos novos ganham a pasta deles. Veja [Armazenamento](storage.md).
- **Backup**: o backup do seu trabalho, os backups automáticos semanais e a restauração. Veja [Backup e restauração](backup.md).
- **Sobre**: a versão do Bardo, as atualizações, o FFmpeg que vem com ele, os avisos de terceiros, a exportação de diagnóstico e as tarefas de teste. Veja [Sobre o Bardo](about.md).

**IA**

- **Chaves e planos**: uma chave por provedor de IA, guardada no Gerenciador de Credenciais do Windows, e os planos em que você faz login no lugar de uma chave. Veja [Suas chaves de API](api-keys.md).
- **Quem faz o trabalho**: quem escreve, revisa, pesquisa, desenha, transcreve e ranqueia, e se quem paga é uma chave ou um plano. Veja [Escolher quem faz o trabalho de IA](ai-providers.md).
- **Checagens**: quando o Bardo avisa de material de terceiros, trechos citados, variedade e ritmo. Veja [Configurações das checagens](checks-settings.md).

**Produção**

- **Dossiê**: como um dossiê é pesquisado e quais licenças a mídia encontrada pode ter. Veja [Configurações do dossiê](dossier-settings.md).
- **Acervos de mídia**: onde a mídia de um dossiê é buscada. Veja [Acervos de mídia](media-banks.md).
- **Guias de movimento**: quais renderizadores desenham guias de movimento e qual desenha por padrão. Veja [Guias de movimento](motion-guide-settings.md).
- **Cenas livres**: qual navegador filma as cenas livres, e o teste dele. Veja [Cenas livres](custom-scene-settings.md).
- **Cenas 3D**: o Blender que desenha as [cenas 3D](scenes.md#3d), o teste dele e a placa que desenha. Veja [Cenas 3D](3d-scene-settings.md).

**Publicação**

- **Redes**: os apps com que o Bardo entra no YouTube, no Instagram e no TikTok. Veja [Credenciais de app das redes](app-credentials.md).
- **Publicação**: se os Reels agendados saem com o Bardo fechado. Veja [Publicar com o Bardo fechado](background-agent.md).
- **Métricas**: quando os números dos seus posts sincronizam sozinhos. Veja [Sincronizar métricas](metrics-sync.md).

**Este projeto**

- **Este projeto**: as chaves e os orçamentos próprios do projeto aberto. Veja [As chaves próprias de um projeto](project-keys.md).

<a id="search"></a>
## Buscar nas configurações

O campo em cima da lista busca toda opção pelo nome, não só os lugares: digite *densidade*, *vozes* ou *rota do claude*. Uma palavra acha uma opção pelo nome dela, pelo lugar ou pelo que ela faz; acentos e maiúsculas não contam. Escolha um resultado, ou aperte ↓ e Enter, e o lugar abre naquela opção, com um contorno em volta dela por um momento; a linha de uma chave também se abre. Esc limpa a busca e traz a lista de volta.

<a id="narrow"></a>
## Numa janela estreita

Onde um lugar ficaria com pouco espaço ao lado da lista, a lista é uma página própria: um lugar abre por cima dela, e a seta antes do nome do lugar no cabeçalho volta para a lista, como Esc. Um link para uma configuração abre o lugar dela direto.

<a id="forms"></a>
## Dentro de um lugar

Cada lugar tem o próprio tour: **Tour desta tela** no menu de ajuda (o **?** do cabeçalho), ou Shift+F1, começa o do lugar em que você está.

Um lugar é um formulário em grupos: o nome do grupo em letras pequenas maiúsculas e, depois, os campos dele, lado a lado em duas colunas quando há espaço e um embaixo do outro quando não há. **Mais no guia**, ao lado do nome de um grupo, abre a seção sobre ele. A linha embaixo de um campo diz o que a sua escolha faz; quando uma configuração precisa de mais palavras que o nome, aponte para o nome para ler. Um número é digitado: Enter, ou sair do campo, salva o mais próximo que a configuração aceita. Quando uma mudança não pôde ser salva, um aviso em cima do campo diz por quê. O que são as chaves de provedores, os planos, os apps das redes e o estilo da interface está no menu do botão de ajuda, no alto da tela. Uma marca de informação continua onde uma escolha define quanto um clique posterior custa. Em Aparência, **Tema** reúne o modo, os temas e o destaque; **Espaço na tela**, a densidade, o tamanho da interface e a barra lateral; e **Ao trabalhar**, a visualização das cenas, a tela inicial e o chat da cena.

<a id="interface-style"></a>
## Estilo da interface

O estilo da interface decide onde cada tela coloca as suas partes e a forma que elas têm; as telas fazem as mesmas coisas em todo estilo da interface, e o [tema](#theme) dá as cores.

- **Bancada**: uma ferramenta de estúdio para sessões longas. Barra lateral com os lugares do projeto e a biblioteca global, e os detalhes ao lado do que você escolhe.
- **Palco**: a imagem na frente, na cor do projeto aberto. A navegação e os detalhes são cartões que flutuam sobre um fundo levemente tingido com o [destaque](#accent), os botões são redondos, as ações de uma etapa ficam no fim da linha das etapas, e as cenas de um vídeo aparecem como galeria. Vídeos e a Visão geral mostram cartões com a imagem de cada vídeo. Onde a linha fica curta, as etapas que não são a da tela aparecem só como as suas marcas; aponte para uma para ler o nome.
- **Caderno**: o vídeo como um documento lido de cima a baixo. Sem painéis e sem cartões: linhas finas e espaço em branco, em Instrument Sans. A navegação é uma coluna de nomes sem ícones, com um ponto antes do lugar em que você está; numa janela estreita ela se recolhe num botão de menu no alto à esquerda da janela, que a abre por cima da tela até você escolher um lugar, apertar Esc ou clicar ao lado. O Tab e ↑, ↓ passam pelos lugares, e o Enter abre um deles. O texto de uma página fica numa coluna boa de ler (680 px), e tabelas como a de Custos usam o espaço que houver. As cenas de um vídeo aparecem na [leitura](scenes.md#view): a cena que você escolhe abre onde está. Vídeos e a Visão geral mostram cada vídeo como texto ao lado da imagem.

As cenas do mesmo vídeo em cada estilo da interface, no tema Papel:

![Bancada: as cenas em tabela, com os detalhes da cena escolhida ao lado](../images/style-bancada-pt.jpg)

![Palco: as cenas em galeria de cartões sobre um fundo tingido com a cor do projeto](../images/style-palco-pt.jpg)

![Caderno: as cenas em leitura, uma coluna de texto com a imagem de cada cena à direita](../images/style-caderno-pt.jpg)

Outros estilos da interface vão aparecer aqui. Trocar mantém a tela e a seleção em que você está, e um tour em andamento continua no novo estilo.

A Bancada entra no lugar dos dois layouts anteriores, Workspace e Studio. Um perfil que usava qualquer um deles abre na Bancada com o seu tema, e um que usava o Studio continua com as cenas em tabela ([Visualização das cenas](#scenes-view)). O que a barra de status do Studio mostrava continua à vista: as tarefas em andamento, numa linha à direita da barra de título, e o gasto do mês, em **Custos** na barra lateral, com os orçamentos na dica dele ([Como se localizar](overview.md#navigation)).

A janela do Bardo vai até 640 × 600, metade de uma tela de notebook em escala de 150 %, para caber ao lado de outra janela. Uma janela mais estreita abre espaço em vez de cortar algo. Com menos de 1200 px de largura, os resumos ao lado da tela passam para baixo dela e os detalhes ao lado do que você escolhe estreitam. Com menos de 960 px, a barra lateral vira uma coluna de ícones (aponte para um para ver o nome), a linha de tarefas sai da barra de título e vai para a dica do ícone **Tarefas**, o painel Tarefas abre por cima da tela em vez de ao lado, e os detalhes deixam de ficar ao lado da lista: um lugar abre na lista dele, e eles ficam por cima do lado direito dela quando você os abre com o botão deles na barra acima (**Sugerir ideias…** em Ideias, **Pesquisar…** em Pesquisa, **Detalhes da cena** em Cenas e Clipes) ou escolhe uma cena. **Fechar os detalhes** ou Esc os guarda. Cada lugar fica como você o deixou até você fechar o Bardo. O editor funciona em qualquer largura: numa janela estreita as abas do painel de cenas e mídia, as ferramentas e os controles de reprodução passam para mais linhas, mas a imagem tem mais espaço numa janela larga.

A partir de 1200 px de largura, a Visão geral, Vídeos, Custos, Desempenho e as contas de rede de um canal ocupam a janela inteira, e as cenas de um vídeo na leitura também. A partir de 1600 px, a lista do Mundo e os cortes de um vídeo também a ocupam, e Vídeos mostra cartões em todos os estilos. Um formulário com vários grupos (um personagem, um produto, um canal, um narrador, a maioria dos lugares das Configurações) os põe em duas colunas a partir daí. O que você lê, como um roteiro ou este guia, mantém a largura e fica no meio.

<a id="follow"></a>
## Modo

**Modo** diz qual dos seus dois temas aparece: **Claro**, **Escuro** ou **Windows**, que troca entre eles quando o Windows troca entre o modo claro e o escuro (a linha embaixo da escolha diz em qual o Windows está agora). Você escolhe um tema para o modo claro e um para o modo escuro, logo abaixo; mudar o modo nunca muda nenhum dos dois.

Um perfil de antes de o modo existir fica com o que tinha: o que mostrava sempre o mesmo tema abre nesse tema, no modo dele, e o que seguia o Windows continua seguindo, com os mesmos dois temas.

<a id="theme"></a>
## Tema

Dez temas de interface, cada um conferido quanto ao contraste do texto (o cartão diz qual nível do WCAG ele atende):

| Tipo | Temas |
| --- | --- |
| Claro | Papel, Areia |
| Escuro | Grafite, Ardósia |
| Alto contraste | Alto contraste claro, Alto contraste escuro |
| Terminal | Ouro Negro, Latão, Fósforo (escuro), Fósforo Claro |

Um tema claro ou escuro é só cores: a fonte e a forma dos cantos vêm do [estilo da interface](#interface-style) (a Bancada desenha em Geist, com algarismos de uma só largura para que se alinhem; o Palco em Barlow, com os títulos num corte condensado dela; o Caderno em Instrument Sans). Os temas de terminal desenham tudo numa fonte monoespaçada, com cantos retos, e os de alto contraste mantêm a fonte do Windows e contornos mais grossos, em qualquer estilo da interface. Os temas são cartões sob **Claro** e **Escuro**, cinco por linha ou, com menos espaço, três e dois ([mostrar](bardo:show/settings/appearance#appearance-theme)): um clique faz de um tema o tema do modo dele, e ele aparece na hora quando esse é o modo à mostra. As setas andam entre os cartões, e Enter ou Espaço escolhe um.

<a id="accent"></a>
## Destaque

O destaque é a cor do botão principal de uma tela, da linha e da aba selecionadas, dos links e das chaves ligadas. Três jeitos de escolher ([mostrar](bardo:show/settings/appearance#appearance-accent)):

- **Automático** (o padrão): o destaque do próprio tema na Bancada; a cor do projeto aberto no Palco, que também tinge o fundo com ela; o do próprio tema no Caderno.
- **Do projeto**: a cor do projeto aberto, para cada projeto ter a própria cara. Sem projeto aberto, aparece o destaque do tema.
- uma das **oito cores** que um projeto pode ter, cada uma com o nome quando você aponta para ela ou chega nela pelo teclado.

Cada cor é desenhada para o tema em que aparece, então o texto sobre ela e ao lado dela mantém o contraste, e ela nunca parece um aviso ou um erro. O contorno de foco, os avisos e os erros mantêm as próprias cores. Os temas de alto contraste e de terminal trazem o próprio destaque: num deles o controle mostra só esse destaque e diz isso, e a sua escolha fica guardada para os outros temas.

<a id="density"></a>
## Densidade

Quanto espaço as linhas, os campos, os botões e os vãos entre eles ocupam ([mostrar](bardo:show/settings/appearance#appearance-density)): **Compacta** mostra mais na tela, **Confortável** é o padrão, **Espaçosa** dá mais ar a cada coisa. O texto mantém o tamanho nas três, e as imagens e o editor também.

<a id="interface-size"></a>
## Tamanho da interface

O tamanho em que o texto e os espaços são desenhados, juntos ([mostrar](bardo:show/settings/appearance#appearance-size)): **90%**, **100%** (o padrão), **110%** ou **125%**. Tudo acompanha: o texto, as linhas, os campos, os botões, a barra lateral e as miniaturas das listas. Duas coisas mantêm o tamanho: uma imagem mostrada para você revisar (uma cena na galeria, uma prévia) e o editor, que fica em 100% sob uma barra de título que segue a sua escolha. Nenhum texto é desenhado com menos de 11 px, então em 90% as legendas menores ficam como estão enquanto o resto diminui.

Um tamanho maior pede uma janela maior, porque cada coisa ocupa mais espaço: o Bardo arruma a tela pelo espaço que a janela tem no seu tamanho, então em 125% uma janela de 1200 px de largura é arrumada como uma de 960 px em 100%. Numa janela pequena demais para um tamanho acima de 100% (menos de 704 × 616 px para 110%, menos de 800 × 700 px para 125%) o Bardo mostra o maior tamanho que cabe, avisa embaixo da escolha, e volta ao seu quando a janela cresce. A sua escolha continua salva enquanto isso. O [Buscar ou ir para](what-bardo-is.md#search) oferece cada tamanho pelo nome, e o [arquivo de configurações](backup.md#settings-file) leva a escolha.

<a id="sidebar"></a>
## Barra lateral

Se a barra lateral mostra os lugares pelo nome ou como uma coluna de ícones ([mostrar](bardo:show/settings/appearance#appearance-sidebar)):

- **Automática** (o padrão): inteira a partir de 960 px de janela, só ícones numa janela mais estreita.
- **Sempre inteira**: pelo nome em qualquer janela. Numa janela estreita a tela ao lado fica com o que sobra.
- **Sempre recolhida**: só ícones em qualquer janela, para a tela ter o espaço. Aponte para um ícone para ver o nome.

No Caderno, a barra recolhida é um menu no alto, no lugar dos ícones.

<a id="scenes-view"></a>
## Visualização das cenas

Como as etapas Cenas e Clipes mostram as cenas de um vídeo, em todos os vídeos:

- **A do estilo da interface**: a visualização que o estilo da interface traz. Na Bancada, a tabela; no Palco, a galeria; no Caderno, a leitura.
- **Tabela**: uma linha por cena, com a imagem, o tempo, a narração e o prompt da imagem, e a imagem, o clipe, o modelo e o custo em colunas.
- **Galeria**: uma imagem por cena, no formato do vídeo, com o número, o tempo e a narração embaixo. Na janela mais estreita ela dá lugar à tabela.
- **Leitura**: uma linha por cena, com o tempo, a narração sobre o prompt e uma imagem pequena. A cena que você escolhe abre onde está, com os seus detalhes, e nenhum painel aparece ao lado das cenas. A partir de 1200 px de largura, as cenas ocupam a largura da página. Na janela mais estreita ela dá lugar à tabela.

As duas etapas têm a mesma escolha acima das cenas ([Cenas](scenes.md#view)). Na tabela e na galeria a cena escolhida abre ao lado das cenas, na leitura onde está, e ↑, ↓ e Enter funcionam do mesmo jeito nas três ([Atalhos de teclado](shortcuts.md#lists)).

<a id="start-screen"></a>
## Tela inicial

Onde o Bardo abre ([mostrar](bardo:show/settings/appearance#appearance-start-screen)): na **Visão geral** (o padrão) ou no **último vídeo aberto**, na etapa em que ele está. Se esse vídeo não existe mais (apagado, arquivado ou de um projeto que não é o aberto), o Bardo abre na Visão geral. Depois de restaurar um backup, o Bardo abre no que a restauração precisa de você, seja qual for a escolha aqui.

<a id="chat-placement"></a>
## Chat da cena

Onde **Ajustar com IA** abre o [chat da cena](scenes.md#chat), nas etapas Cenas e Clipes:

- **Ao lado da cena** (o padrão): nos detalhes da cena, sob a imagem ou o clipe, para o que está sendo mudado ficar à vista.
- **Embaixo**: um painel sob as cenas, da largura da tela, com uma imagem da cena à esquerda. Arraste a borda de cima para deixá-lo mais alto ou mais baixo; **Voltar para a cena** o fecha.
- **Flutuante**: uma caixa sobre a tela ao lado da cena escolhida, que se move com a sua escolha. Arraste a barra de cima para pô-la onde quiser: aí ela fica ali enquanto você escolhe outras cenas, até você fechá-la.

Embaixo e flutuante, o chat acompanha a cena que você escolhe, então escolher outra cena mostra o chat dela. O cabeçalho do chat tem a mesma escolha, no menu ao lado de **Voltar para a cena**, e qualquer um dos dois lugares salva a escolha no seu perfil. Numa janela pequena (com menos de 960 pixels de largura ou 700 de altura) o painel e a caixa cobririam as cenas, então o chat aparece ao lado da cena e avisa; aumentar a janela o põe de volta onde você escolheu.

<a id="appearance-button"></a>
## O botão Aparência

Na barra de título de toda tela, e sobre o editor, o botão **Aparência** ([mostrar](bardo:show/settings/appearance#appearance-button)) abre um painel pequeno com as escolhas que mais se experimentam: o estilo da interface, o modo, o tema do modo à mostra, o destaque e a densidade. Cada escolha vale na hora e fica salva; o painel continua aberto para você tentar outra, e a tela embaixo dele mantém o lugar, a seleção e o que você estava digitando. A última linha, **Todas as opções em Configurações › Aparência**, abre este lugar. O [Buscar ou ir para](what-bardo-is.md#search) também abre o painel, e oferece cada uma das escolhas dele pelo nome. Numa janela com menos de 960 px de largura o botão mostra só o ícone.

Pelo teclado: Tab chega ao botão e aos grupos do painel, as setas andam dentro de um grupo, Enter ou Espaço escolhe, e Esc fecha o painel e volta para o botão. Sobre o editor o painel diz **O editor mantém a própria aparência**: o editor desenha nas próprias cores, mais escuras, em qualquer tema.
