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
## As abas

As abas ficam no alto da tela e passam para outra linha quando a janela é estreita, cada aba inteira.

- **Chaves de API**: o motor de decisão e uma chave por provedor de IA, guardada no Gerenciador de Credenciais do Windows. Veja [Suas chaves de API](api-keys.md).
- **Redes**: os apps com que o Bardo entra no YouTube, no Instagram e no TikTok. Veja [Credenciais de app das redes](app-credentials.md).
- **Publicação**: se os Reels agendados saem com o Bardo fechado. Veja [Publicar com o Bardo fechado](background-agent.md).
- **Aparência**: o estilo da interface, o tema, o idioma da interface, como as cenas aparecem, onde o chat da cena abre e as dicas, abaixo.
- **Métricas**: quando os números dos seus posts sincronizam sozinhos. Veja [Sincronizar métricas](metrics-sync.md).
- **Armazenamento**: a pasta base, onde os projetos novos ganham a pasta deles. Veja [Armazenamento](storage.md).
- **Backup**: o backup do seu trabalho, os backups automáticos semanais e a restauração. Veja [Backup e restauração](backup.md).
- **Sobre**: a versão do Bardo, as atualizações, o FFmpeg que vem com ele, os avisos de terceiros e a exportação de diagnóstico. Veja [Sobre o Bardo](about.md).

As abas ficam numa linha sob o cabeçalho; as que não cabem numa janela estreita esperam no **⋯** do fim dela. Cada aba tem o próprio tour: **Tour desta tela** no menu de ajuda (o **?** do cabeçalho), ou Shift+F1, começa o da aba em que você está.

Cada aba é um formulário em grupos: o nome do grupo em letras pequenas maiúsculas e, depois, os campos dele, lado a lado em duas colunas quando a janela tem espaço e um embaixo do outro quando não tem. O que explica um grupo fica embaixo do nome dele, e o que explica um campo, embaixo do campo: um campo em que você digita ou escolhe numa lista mostra a explicação enquanto você está nele; uma chave de ligar ou uma escolha em botões mostra sempre. Quando essa linha tem mais a dizer, ela termina com **Mais no guia**, que abre a seção sobre o assunto. Quando uma mudança não pôde ser salva, um aviso em cima do campo diz por quê. O que são as chaves de provedores, os planos, os apps das redes e o estilo da interface está no menu do botão de ajuda, no alto da tela. Uma marca de informação continua onde uma escolha define quanto um clique posterior custa. Em Aparência, **Cenas e chat** reúne a visualização das cenas e o chat da cena, e **Idioma e ajuda**, o idioma da interface, as dicas e o modelo do Pergunte ao Bardo.

<a id="interface-style"></a>
## Estilo da interface

O estilo da interface decide onde cada tela coloca as suas partes e a forma que elas têm; as telas fazem as mesmas coisas em todo estilo da interface, e o [tema](#theme) dá as cores.

- **Bancada**: uma ferramenta de estúdio para sessões longas. Barra lateral com os lugares do projeto e a biblioteca global, e os detalhes ao lado do que você escolhe.

Outros estilos da interface vão aparecer aqui. Trocar mantém a tela e a seleção em que você está, e um tour em andamento continua no novo estilo.

A Bancada entra no lugar dos dois layouts anteriores, Workspace e Studio. Um perfil que usava qualquer um deles abre na Bancada com o seu tema, e um que usava o Studio continua com as cenas em tabela ([Visualização das cenas](#scenes-view)). O que a barra de status do Studio mostrava continua à vista: as tarefas em andamento, numa linha à direita da barra de título, e o gasto do mês, em **Custos** na barra lateral, com os orçamentos na dica dele ([Como se localizar](overview.md#navigation)).

A janela do Bardo vai até 640 × 600, metade de uma tela de notebook em escala de 150 %, para caber ao lado de outra janela. Uma janela mais estreita abre espaço em vez de cortar algo. Com menos de 1200 px de largura, os resumos ao lado da tela passam para baixo dela e os detalhes ao lado do que você escolhe estreitam. Com menos de 960 px, a barra lateral vira uma coluna de ícones (aponte para um para ver o nome), a linha de tarefas sai da barra de título e vai para a dica do ícone **Tarefas**, o painel Tarefas abre por cima da tela em vez de ao lado, e os detalhes ficam por cima do lado direito da lista: aparecem quando você escolhe um item, e o botão **Fechar os detalhes** deles, ou Esc, os guarda até a próxima escolha ou até **Mostrar os detalhes**, o botão que fica naquele canto. O editor funciona em qualquer largura: numa janela estreita as abas do painel de cenas e mídia, as ferramentas e os controles de reprodução passam para mais linhas, mas a imagem tem mais espaço numa janela larga.

<a id="follow"></a>
## Seguir o Windows

**Seguir o Windows** troca entre um tema claro e um escuro, à sua escolha, quando o Windows troca entre o modo claro e o escuro. Escolha os dois ao lado.

<a id="theme"></a>
## Tema

Dez temas de interface, cada um conferido quanto ao contraste do texto (o cartão diz qual nível do WCAG ele atende):

| Tipo | Temas |
| --- | --- |
| Claro | Papel, Areia |
| Escuro | Grafite, Ardósia |
| Alto contraste | Alto contraste claro, Alto contraste escuro |
| Terminal | Ouro Negro, Latão, Fósforo (escuro), Fósforo Claro |

Um tema claro ou escuro é só cores: a fonte e a forma dos cantos vêm do [estilo da interface](#interface-style) (a Bancada desenha em Geist, com os números em Geist Mono). Os temas de terminal desenham tudo numa fonte monoespaçada, com cantos retos, e os de alto contraste mantêm a fonte do Windows e contornos mais grossos, em qualquer estilo da interface. **Sempre o mesmo tema** ([mostrar](bardo:show/settings/appearance#appearance-theme)) fica com o que você clicar.

<a id="language"></a>
## Idioma da interface

O idioma da interface define as palavras do próprio Bardo: as telas, as mensagens e este guia. Num perfil novo ele segue o Windows quando o Windows está em português, e fica em inglês nos outros casos. Ele não muda o que o Claude escreve para um canal: isso segue o idioma do próprio canal, definido em [Canais](channels.md#market).

<a id="scenes-view"></a>
## Visualização das cenas

Como as etapas Cenas e Clipes mostram as cenas de um vídeo, em todos os vídeos:

- **A do estilo da interface**: a visualização que o estilo da interface traz. Na Bancada, a tabela.
- **Tabela**: uma linha por cena, com a imagem, o tempo, a narração e o prompt da imagem, e a imagem, o clipe, o modelo e o custo em colunas.
- **Galeria**: uma imagem por cena, no formato do vídeo, com o número, o tempo e a narração embaixo. Na janela mais estreita ela dá lugar à tabela.

As duas etapas têm a mesma escolha acima das cenas ([Cenas](scenes.md#view)). Nas duas visualizações a cena escolhida abre ao lado das cenas, e ↑, ↓ e Enter funcionam do mesmo jeito ([Atalhos de teclado](shortcuts.md#lists)).

<a id="chat-placement"></a>
## Chat da cena

Onde **Ajustar com IA** abre o [chat da cena](scenes.md#chat), nas etapas Cenas e Clipes:

- **Ao lado da cena** (o padrão): nos detalhes da cena, sob a imagem ou o clipe, para o que está sendo mudado ficar à vista.
- **Embaixo**: um painel sob as cenas, da largura da tela, com uma imagem da cena à esquerda. Arraste a borda de cima para deixá-lo mais alto ou mais baixo; **Voltar para a cena** o fecha.
- **Flutuante**: uma caixa sobre a tela ao lado da cena escolhida, que se move com a sua escolha. Arraste a barra de cima para pô-la onde quiser: aí ela fica ali enquanto você escolhe outras cenas, até você fechá-la.

Embaixo e flutuante, o chat acompanha a cena que você escolhe, então escolher outra cena mostra o chat dela. O cabeçalho do chat tem a mesma escolha, no menu ao lado de **Voltar para a cena**, e qualquer um dos dois lugares salva a escolha no seu perfil. Numa janela pequena (com menos de 960 pixels de largura ou 700 de altura) o painel e a caixa cobririam as cenas, então o chat aparece ao lado da cena e avisa; aumentar a janela o põe de volta onde você escolheu.

<a id="tours"></a>
## Dicas

Cada tela, etapa e aba das Configurações tem o próprio tour, que nunca começa sozinho. Com **Oferecer tours em telas novas** ligado, o botão de ajuda de uma tela mostra **Tour desta tela** até você fazer ou pular o tour dela (numa janela a partir de 960 px de largura), e o tour aparece como **Novo** no menu de ajuda; desligado, o botão é sempre só o **?** e os tours continuam no menu dele. **Reiniciar tours**, no menu de ajuda, mostra todos os tours como nunca vistos e oferece o tour de boas-vindas de novo.

<a id="help-model"></a>
## Pergunte ao Bardo

Qual modelo responde o [Pergunte ao Bardo](ask-bardo.md): o **modelo rápido** (o padrão), que responde em poucos segundos por uma fração de centavo por pergunta, ou o **modelo principal**, com que o Bardo escreve todo o resto, mais lento e alguns centavos por pergunta. Os dois são pagos com a chave do Claude do app, e cada pergunta mostra o preço antes de você perguntar. [Mostre para mim](bardo:show/settings/appearance#appearance-help-model).
