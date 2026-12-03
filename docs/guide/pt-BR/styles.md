---
id: styles
title: Estilos
group: production
place: styles
tour: styles
---

# Estilos

**Estilos** é onde ficam os jeitos de fazer os seus vídeos. Tem duas partes: **Estilos visuais**, o catálogo de visuais em que o Bardo desenha um vídeo, e **Estilos aprendidos**, jeitos de fazer vídeos escritos em texto: como eles são, como cortam, como o roteiro é montado, a música, a narração e os assuntos. Os estilos do projeto aberto ficam em [Estilos](bardo:go/styles); o que todo projeto pode usar fica na [aba Estilos da biblioteca global](bardo:go/library/styles). Escrever um estilo não custa nada: um estilo é texto. Só a análise de um [vídeo de referência](#reference-videos) é paga. [Mostre a tela para mim](bardo:tour/styles).

<a id="parts"></a>
## Estilos visuais e estilos aprendidos

A chave no topo da tela escolhe a parte:

- **Estilos visuais** lista os 26 visuais do catálogo (fotorrealista, anime, mangá, aquarela, massinha e assim por diante). São do próprio Bardo e não são editados aqui.
- **Estilos aprendidos** lista os estilos que você escreveu, e é onde você escreve um novo.

<a id="catalog"></a>
## O catálogo de estilos visuais

Escolha um estilo do catálogo para ler **O que o Bardo acrescenta a cada imagem**: o texto, em inglês porque é o que os modelos de desenho leem, que entra em cada imagem de cena, retrato do elenco e fundo de miniatura de um vídeo naquele estilo. Um estilo cujas imagens parecem fotografia ou filme avisa isso.

O catálogo está aqui para consulta. A escolha de um estilo é feita nas configurações de um canal ([Estilo visual](channels.md#style)) ou em um vídeo ([Estilo visual](projects.md#style)).

<a id="learned"></a>
## Seus estilos aprendidos

Um estilo aprendido é uma descrição de técnica, nunca a cópia de um vídeo. A lista mostra:

- os estilos do projeto aberto;
- as **cópias vinculadas** dele, com a etiqueta **Vinculado**, que seguem um estilo de outro projeto;
- os estilos **globais**, com a etiqueta **Global**, que todo projeto pode usar.

Sem projeto aberto, na aba da biblioteca global, a lista tem só os estilos globais, e um estilo novo é criado ali.

**Novo estilo aprendido** abre um formulário vazio; escolher um estilo abre ele para edição. O nome é único entre os estilos do mesmo dono, sem diferenciar maiúsculas de minúsculas: um projeto e a biblioteca global podem ter cada um o seu *Atlas*. Um estilo global é usado por referência: editar ele muda para todos os projetos. **Trazer para o projeto** faz uma cópia que é do projeto em vez disso.

Por enquanto um estilo é guardado, editado e compartilhado. Usar um estilo em um canal ou em um vídeo chega em uma próxima versão.

Sem projeto aberto, a entrada **Estilos** de um projeto não tem onde salvar um estilo novo: **Criar estilo** fica desativado e diz por quê ao lado. **Criar na biblioteca global** salva o que o formulário tem como estilo global e abre ele na aba **Estilos** da Biblioteca global, então nada do que você digitou se perde.

<a id="sections"></a>
## Nome e seções

- **Nome** (obrigatório): até 80 caracteres. É seu, para achar o estilo depois, e nunca entra em um prompt.
- Seis **seções**, cada uma com até 4.000 caracteres, e qualquer uma pode ficar vazia:
  - **Visual**: notas de enquadramento, como tipos de plano, composição e como a câmera fica.
  - **Ritmo**: quanto duram as cenas, como a abertura corta, como os planos variam.
  - **Roteiro**: como abre, como se divide, como termina, o tamanho das frases, o tipo de gancho.
  - **Música**: família de gênero, clima, andamento, instrumentos, como se comporta sob a voz. Nunca um artista nem uma faixa.
  - **Narração**: como é falada: ritmo, energia, pausas. Nada sobre quem fala.
  - **Temas**: o território de assuntos, tipos de ângulo, padrões de título e de gancho.

O que você digita é o texto da seção assim que você salva.

<a id="render-line"></a>
## A linha de renderização

A **linha de renderização** é a parte do estilo que um modelo de desenho lê: um parágrafo em inglês, com até 1.000 caracteres, sobre meio, traço, luz, textura e paleta. Ela fica separada da seção **Visual**, cujas notas de enquadramento são para quem planeja as cenas. Quebras de linha viram espaços, então ela é sempre um parágrafo só. Pode ficar vazia.

Uma linha de renderização não pode começar com as palavras de abertura de um estilo do catálogo: seria o estilo do catálogo com outro nome. Descreva o visual com as suas palavras.

<a id="names"></a>
## Os nomes ficam de fora

Um estilo descreve técnica e não cita ninguém. A cada salvamento o Bardo confere a linha de renderização e cada seção em busca de nomes de estúdios, franquias, marcas e artistas. O campo que tiver um nome fica marcado com o nome a tirar, e nada é salvo até todos os campos marcados estarem limpos. A conferência procura palavras inteiras, com maiúsculas ou minúsculas e com ou sem acento, então uma palavra comum que apenas contém um nome passa. Um nome que também é uma palavra comum em inglês (*marvel*) é recusado do mesmo jeito: use outra palavra.

<a id="in-use"></a>
## Pôr um estilo em uso

Um estilo aprendido só age onde você liga, e só pelas seções que você liga.

- Um canal pode ter um **Estilo padrão**: em [Canais](channels.md#default-style), abaixo do formulário, escolha um estilo aprendido e as seções em uso. É opcional.
- Todo vídeo tem **Estilo deste vídeo**, nas [configurações](projects.md#learned-style) dele: segue o padrão do canal, tem um estilo próprio com as próprias seções ou não tem nenhum.

Quatro seções têm chave, e cada uma vai para um lugar. **Roteiro** e **Narração** vão para o prompt do roteiro, **Ritmo** para o plano de cenas e **Música** para o prompt de música. Uma seção sem texto não tem o que ligar. A seção Visual e a linha de renderização ainda não atuam em um vídeo, e Temas é para a etapa de ideias.

O texto de uma seção ligada entra depois do prompt, sob um título que diz para que serve; um [modelo](templates.md#variables) que coloca a variável da seção decide onde o texto entra. Onde o narrador e o estilo discordam, o tom do narrador decide as palavras e o estilo decide a estrutura. Com todas as seções desligadas, nada é acrescentado.

Nada do que já foi feito muda quando você muda o texto de um estilo, o padrão de um canal ou a escolha de um vídeo: o próximo roteiro, plano de cenas e prompt de música seguem a mudança.

<a id="reference-videos"></a>
## Vídeos de referência

Um estilo aprendido pode ser aprendido com vídeos. Abaixo das ações, **Vídeos de referência** lista os vídeos com que um estilo seu é aprendido, no máximo 8. Um **vídeo de referência** é um arquivo de vídeo neste computador que é seu ou que você pode usar desta forma. O Bardo analisa um **trecho** dele e guarda o que foi escrito sobre ele: descrições, medidas e momentos. Nunca guarda o vídeo, o som nem uma transcrição.

**Adicionar vídeo de referência** pede:

- o **arquivo**;
- um **rótulo**, se você quiser, para distinguir os vídeos. O Bardo nunca o preenche com o nome do arquivo e nunca o envia em um prompt; sem rótulo, o vídeo é chamado pelo número;
- onde o **trecho começa**, em minutos e segundos (`1:30`). O Bardo analisa a partir dali por no máximo o [limite de análise](api-keys.md#analysis-limit), 10 minutos se você não mudou, e diz qual parte é essa;
- a sua **confirmação** de que o vídeo é seu ou de que você pode usá-lo desta forma. Nada é analisado sem ela.

Antes de começar, o formulário mostra o máximo que a análise pode custar. Esse preço é um teto: o que fica registrado em [Custos](costs.md#style-analysis) nunca é maior. Uma análise que levaria o Gemini além do orçamento pergunta antes. Ela precisa de uma chave do Gemini ([Chaves de API](api-keys.md)).

**Adicionar e analisar** inicia uma tarefa de **Aprendizado de estilo**, que também aparece em [Tarefas](jobs.md), onde você pode pará-la. Para cada vídeo, o Bardo faz uma cópia pequena do trecho (360 linhas, dois quadros por segundo, som mono), envia para a API Gemini do Google, manda analisar e pede a remoção assim que a análise termina; o Google a remove em até 48 horas de qualquer forma. A cópia pequena no seu computador é apagada como quer que a tarefa termine. Se uma remoção falha, o Bardo mantém o arquivo numa lista e pede de novo quando um aprendizado posterior termina e quando o Bardo abre da próxima vez. Veja a [política de privacidade](privacy.md#shared).

Enquanto um estilo está sendo aprendido, não dá para adicionar, rotular nem remover os vídeos de referência dele, e o estilo não pode ser excluído. Um vídeo cuja análise falha não para os outros: ele diz o motivo, e **Analisar os que estão sem análise** tenta de novo, com o preço mostrado antes. Uma análise cuja resposta chegou nunca é paga duas vezes, mesmo que a tarefa tenha parado logo depois. Remover um vídeo de referência remove a análise e as medidas dele; o texto do estilo não muda.

Uma cópia vinculada não guarda vídeos de referência nem aprende mais nada; use **Desvincular** para torná-la do projeto.

<a id="analysis"></a>
## O que uma análise guarda

**Detalhes**, em um vídeo de referência, abre o rótulo, **Remover** e o que foi guardado:

- **Medidas**, tiradas do próprio arquivo pelo Bardo e não pelo modelo: planos por minuto, o plano médio e a mediana, e o volume do som em LUFS. A parte do trecho que tem música é estimativa do modelo, e isso está dito.
- A **análise**: o assunto do vídeo e o que ele ensinou sobre cada uma das seis seções, no idioma em que o Bardo estava quando ela rodou. Uma seção sobre a qual o vídeo não ensinou nada diz isso.
- **Momentos**: instantes do vídeo que vale rever, cada um com uma linha sobre o que mostra.
- **Nomes encontrados**, listados só para ficarem fora do texto de um estilo.

Uma análise descreve técnica. Ela não guarda nenhuma citação com mais de 8 palavras: uma mais longa é retirada antes de qualquer coisa ser salva, e cada campo tem um limite de tamanho. A análise não muda sozinha o texto do estilo.

<a id="delete"></a>
## Onde é usado, e excluir

Junto das ações, **Onde é usado** lista os projetos que têm uma cópia vinculada seguindo o estilo, os canais que o têm como estilo padrão e os vídeos que o têm como estilo próprio. **Excluir** mostra a mesma lista antes de remover qualquer coisa: cada uma dessas cópias fica com o texto que tem e se torna independente, e avisa uma vez; cada um desses canais e vídeos fica sem estilo, e um vídeo que perde o estilo próprio não passa a seguir o canal. Tudo o que já foi escrito com o estilo fica como está. Não dá para desfazer a exclusão.

<a id="sharing"></a>
## Compartilhar com outros projetos

Abaixo das ações, **Compartilhamento** marca um estilo como **Compartilhável** para seus outros projetos, exporta uma cópia para um deles, torna o estilo global ou o salva em um arquivo `.bardo-item`; **Importar de outro projeto** e **Abrir arquivo de item…**, no topo, trazem um para cá. Uma cópia vinculada segue toda mudança do original e não pode ser editada até você **Desvincular**, o que mantém o texto dela. O arquivo de um estilo guarda só o texto, sem os vídeos de referência. Uma cópia vinculada também não guarda nenhum; uma cópia independente leva as análises, as medidas e os momentos, nunca o caminho de um arquivo. O texto que chega em um arquivo passa pela mesma conferência de nomes antes de ser guardado, e o arquivo abre como cópia independente; um Bardo mais antigo que este recusa o arquivo de um estilo. Veja [Compartilhar entre projetos](global-library.md#sharing).

<a id="backup"></a>
## Backups e pacotes de projeto

Os [backups](backup.md) levam os seus estilos, e um [pacote de projeto](your-projects.md#export) leva os do projeto, cada um com as análises, as medidas e os momentos dos vídeos de referência. O [arquivo de configurações](settings.md) não leva: ele guarda preferências, não o seu trabalho. Ele leva, sim, o nome do [estilo padrão](channels.md#default-style) de um canal e as seções dele, e uma cópia do Bardo que tenha um estilo com esse nome o dá ao canal. Excluir um projeto exclui os estilos dele; os globais ficam.
