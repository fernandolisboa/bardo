---
id: personas
title: Narradores
group: production
place: narrators
tour: personas
---

# Narradores

Uma persona é um narrador: uma voz da sua conta na ElevenLabs ou uma das vozes do Gemini, do Google, um tom, um estilo de roteiro e os ajustes com que a voz lê. Uma persona pertence a um projeto, ou à [Biblioteca global](global-library.md) para todo projeto usar: uma pode narrar para vários canais, e cada canal tem uma padrão ([Projetos e etapas](projects.md#narrator)). Elas ficam em [Narradores](bardo:go/narrators). [Mostre a tela para mim](bardo:tour/personas).

<a id="library"></a>
## Seus narradores

Na entrada **Narradores** de um projeto, a lista traz as personas do projeto e as globais que os canais e vídeos dele usam, marcadas como **Global**; a aba **Narradores** da Biblioteca global traz as globais. O Bardo vem com quatro personas globais, duas em inglês e duas em português. **Novo narrador** cria uma onde você está: no projeto, na entrada dele, ou na biblioteca global, na aba dela. Escolher uma a abre para edição, com o nome dela no título, a [aparência](#look) quando ela tem uma e onde ela é usada. Um canal ou vídeo de um projeto pode usar as personas do projeto e as globais.

Sem projeto aberto, a entrada **Narradores** de um projeto cria na biblioteca global: **Novo narrador** abre um formulário vazio, um aviso no topo dele diz para onde ele vai e que um projeto aberto no [seletor de projetos](bardo:show/app#open-project) o recebe em vez disso, e o botão do formulário diz **Criar na biblioteca global**. Ele salva a persona como global e abre ela na aba **Narradores** da Biblioteca global.

Uma persona global é usada por referência: salvá-la muda o narrador de todo canal e vídeo que a usa, em qualquer projeto, então o Bardo lista esses lugares (*Projeto › Canal*, ou *Projeto › Canal › Vídeo*) e pergunta antes. Para mudá-la só neste projeto, use **Trazer para o projeto**: o Bardo faz uma cópia independente que pertence ao projeto, com a aparência, com um nome que você pode mudar (se o projeto já tem uma com esse nome, o Bardo sugere *Nome (Global)*). As mudanças ainda não salvas no formulário vão para a cópia, nunca para a persona global. O que já usa a persona global continua com ela até você escolher a cópia. Os nomes são únicos dentro de um projeto e dentro da biblioteca global. Para mudar o narrador de um canal só, **Duplique** a persona e edite a cópia; a cópia fica com a aparência. Na entrada de um projeto a cópia é do projeto; na aba da Biblioteca global ela é global.

<a id="voice"></a>
## A voz

**Escolher uma voz** lista as vozes de cada provedor com chave em Configurações, cada provedor sob o próprio título:

- **ElevenLabs**: as vozes da sua conta na ElevenLabs, clones incluídos; cada uma tem uma prévia gratuita da ElevenLabs.
- **Google**: as trinta vozes prontas do Gemini, cada uma com o seu caráter (*Bright*, *Firm*, *Warm*…). Elas não têm prévia gratuita: ouça uma amostra com seus ajustes ([Ouvir antes](#sample)). Clones e troca de voz ficam com a ElevenLabs.

Um provedor que não responde avisa sob o próprio título; os outros listam do mesmo jeito. A persona guarda só uma referência à voz, nunca áudio ou chaves. Sob a voz escolhida, o Bardo diz se o provedor ainda a lista; narrar com uma voz que sumiu falharia. É preciso a chave do provedor da voz ([Suas chaves de API](api-keys.md#providers)): ElevenLabs, ou Gemini para as vozes do Google.

<a id="style"></a>
## Tom e estilo de roteiro

O **Tom** diz como o narrador soa ("sóbrio, comedido, sem exagero"), e o **Estilo de roteiro**, como os roteiros são escritos para ele: estrutura, tamanho das frases, ganchos. O Claude lê os dois sempre que escreve o roteiro de um vídeo que esta persona narra.

<a id="presets"></a>
## Presets de geração

Os presets definem como a voz lê. A ElevenLabs usa os valores como são, menos no modelo **Eleven v4**, que não tem **Exagero de estilo** nem **Velocidade** e os deixa de fora; os dois ficam desligados no formulário, com os valores guardados, enquanto esse modelo for [o escolhido](ai-providers.md#narration-model). O Google recebe uma instrução curta em palavras, lida junto com o texto (*ritmo*, *firme ou animada*, *expressiva*); ele não tem ajuste de **Similaridade**, que ignora:

- **Estabilidade**: mais alto é mais estável e uniforme; mais baixo é mais expressivo.
- **Similaridade**: o quanto a narração se mantém fiel à voz original.
- **Exagero de estilo**: amplifica o estilo próprio da voz; 0 desliga.
- **Velocidade**: 100% é o ritmo normal da voz, de 70% a 120%.

<a id="sample"></a>
## Ouvir antes

**Ouvir com estes ajustes** lê uma frase curta (que você pode mudar, até 250 caracteres) com a voz escolhida e os presets como estão agora, salvos ou não. Cada combinação nova é uma chamada paga curta ao provedor da voz, registrada em Custos; uma combinação que você já ouviu toca de novo de graça, a partir deste computador.

<a id="share"></a>
## Salvar e compartilhar

**Criar narrador** ou **Salvar alterações**, no pé do formulário, guarda a persona; o botão acende enquanto o formulário tem alterações. Enquanto está apagado, a linha ao lado diz por quê (numa janela estreita, a dica do botão): nada mudou, ou falta o nome ou a voz. O que você faz com a persona em si fica no menu **⋯** dela, ao lado do título ([mostrar](bardo:show/narrators#persona-share)). Lá, **Exportar para arquivo…** salva um pacote com a persona, uma referência à voz e a aparência quando ela é desenhada, nunca áudio, chaves ou uma foto sua, para usar em outro computador; **Importar de arquivo…**, no mesmo menu, traz uma para cá. Quem importa precisa da mesma voz na própria conta da ElevenLabs (uma voz do Google precisa só de uma chave do Gemini): até o Bardo encontrá-la lá, a persona fica marcada como **Voz não verificada** ou **Voz indisponível** e não pode narrar.

No mesmo menu, as ações de compartilhamento marcam um narrador como **Compartilhável** para seus outros projetos, exportam uma cópia para um deles, tornam o narrador global ou o salvam como arquivo `.bardo-item`; **Importar de outro projeto** e **Abrir arquivo de item…** trazem um para cá. Uma cópia vinculada segue toda mudança do original e não pode ser editada aqui. Veja [Compartilhar entre projetos](global-library.md#sharing).

<a id="realistic"></a>
## Vozes realistas

Marque **Voz sintética realista ou clone de uma pessoa real** quando a voz soa como uma pessoa real: um clone, ou uma voz profissional feita com gravações de alguém. Escolher uma voz clonada ou profissional já marca a opção. As redes pedem que esses vídeos sejam marcados como conteúdo alterado ou sintético, e o Bardo lembra você na exportação.

<a id="look"></a>
## A aparência

A aparência é como esta persona aparece nos clipes de atuação. Uma persona sem aparência não pode atuar. Há dois tipos:

- **Desenhada**: descreva o personagem em **Descreva o personagem** e escolha **Desenhar**. O Claude escreve um prompt de imagem a partir da sua descrição com o [modelo de prompt de aparência](templates.md), só para personagens originais e adultos: ele recusa uma pessoa real e identificável, uma criança ou um personagem protegido por direitos autorais e diz por quê, mesmo que o modelo tenha sido editado. Depois o Nano Banana desenha em formato vertical 2:3. As duas chamadas são estimadas antes de começar e registradas em [Custos](costs.md). O desenho espera revisão em **Novo desenho para revisar**: **Ficar com esta aparência** faz dele a aparência, **Descartar** joga fora, e **Desenhar de novo** troca por um novo. Você precisa das chaves do Claude e do Gemini ([Suas chaves de API](api-keys.md#providers)).
- **Foto sua**: **Importar uma foto minha…** aceita um PNG ou JPEG em que só você aparece, da cintura para cima, de frente para a câmera, com fundo liso, de 300 a 6.000 px de lado e até 10 MB. Marque antes **Só eu apareço nesta foto**. Ela vira a aparência na hora e nunca vai num pacote.

**Aparência realista** fica sempre marcada para uma foto sua, e marcada para um desenho fotorrealista: vídeos em que uma aparência realista atua precisam do rótulo de conteúdo alterado ou sintético das redes. **Remover aparência** apaga depois de perguntar; uma aparência desenhada só volta com um novo desenho. As mudanças nesta seção são salvas na hora, sem **Salvar alterações**. Uma persona importada de um pacote com aparência desenhada a traz como um desenho para revisar.

<a id="look-asset"></a>
## Biblioteca de assets da BytePlus

O Seedance 2.5 no BytePlus ModelArk recusa rostos reais no que recebe, e pode usar uma aparência da sua biblioteca de assets do ModelArk pelo id dela no lugar da imagem ([Como obter cada chave de API](get-api-keys.md#byteplus) explica como adicionar uma). Em **Biblioteca de assets da BytePlus**, escolha o **Tipo**, cole o **Id do asset** (com ou sem `asset://`) e escolha **Salvar asset**:

- Uma **foto sua** só aceita a sua **Semelhança verificada**, a que o ModelArk verificou como sendo você. Enquanto ela não tiver uma, as tomadas dela não podem ser enviadas à BytePlus.
- Uma **aparência desenhada** pode usar um **Personagem pronto** da biblioteca do ModelArk ou um **Retrato virtual** que você fez lá, ou ir como imagem, sem asset nenhum.

Um id vale só para esta aparência: deixa de valer quando você escolhe um desenho ou uma foto nova. **Remover asset** volta a enviar a imagem. O id fica neste computador: nunca vai num pacote de persona nem no arquivo de configurações, e duplicar a persona não o copia.
