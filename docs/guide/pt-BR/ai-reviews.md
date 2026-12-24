---
id: ai-reviews
title: Revisões por IA do seu trabalho
group: production
---

# Revisões por IA do seu trabalho

O Bardo pode revisar o que foi feito para um vídeo e dizer o que deixaria aquilo melhor. É mais uma opinião: ela não muda nada, não trava nada e não começa nada pago. Você lê cada nota e decide.

Hoje ela revisa duas coisas: o **roteiro**, na etapa [Roteiro](bardo:go/videos/script), lido pelo modelo da sua [revisão por IA](ai-providers.md#checks); e a **narração**, na etapa [Narração](bardo:go/videos/narration), comparada com o roteiro palavra por palavra. Quem confere fatos são outras: a [checagem do dossiê](script.md#dossier-check) e a [checagem de afirmações](script.md#claims) de um anúncio.

<a id="script"></a>
## A revisão do roteiro

**Pedir revisão da IA**, no cartão **Revisão do roteiro**, sob o roteiro ([mostrar](bardo:show/videos/script#script-check)), envia o roteiro em frases numeradas, com o título, o ângulo, a duração e o idioma do vídeo. O modelo procura:

- uma abertura que não dá motivo para ficar;
- partes fora de ordem, ou um fio que se perde;
- a mesma ideia dita duas vezes;
- trechos que arrastam;
- frases difíceis de falar ou de seguir de ouvido;
- algo que o título ou o roteiro promete e nunca entrega;
- um final que para antes da hora ou se estica;
- texto com cara de escrito por IA.

**Ela não julga fatos.** O cartão diz isso, e avisa quando nada mais confere os fatos: um vídeo sem [dossiê](dossier.md), ou com um dossiê ainda sem entrada confirmada. Um roteiro sem notas não é um roteiro verdadeiro.

Uma [versão em outro idioma](script.md#versions) é lida ao lado do roteiro de onde foi adaptada, e o modelo procura também sentido perdido ou trocado, expressões traduzidas ao pé da letra, e unidades, datas ou nomes que ficaram como estavam.

O preço e o modelo que vai revisar ficam sob o botão. A revisão lê o roteiro como está salvo, então salve as edições antes. Ela roda como uma tarefa própria ([Tarefas](jobs.md)), uma por vez em cada vídeo: se falhar ou se você cancelar, o roteiro e a tarefa dele ficam como estavam.

<a id="notes"></a>
## As notas

Cada nota cita a frase de que trata, diz o que está errado, por que importa e o que resolveria, e é **Grave** ou **Leve**. Uma nota sobre o roteiro inteiro, ou cuja frase o modelo errou, fica como **Sobre o roteiro todo**. **Nada a apontar** quer dizer que o modelo não tinha notas.

Com mais de cinco abertas, as notas leves ficam recolhidas em uma linha sob as graves; selecione a linha para ler.

- **Dispensar** tira a nota da frente. A linha com quantas foram dispensadas, sob a lista, abre todas, e **Trazer de volta** desfaz.
- **Escrever de novo com estas notas** envia o roteiro e as notas ainda abertas, as recolhidas também, ao modelo que escreve, e ele escreve o roteiro inteiro de novo. Valem as mesmas regras de qualquer escrita do roteiro: o dossiê, ou o briefing de um anúncio. O roteiro novo espera [a sua revisão](script.md#review) ao lado do atual, e o preço fica sob o botão.

A revisão pertence ao texto que ela leu. Mude o roteiro e o cartão diz **Desatualizada**: as notas ficam para você ler, nada é enviado sozinho, e **Pedir outra revisão da IA** lê o roteiro como ele está agora. Mudar quem faz a sua revisão por IA não deixa nenhuma desatualizada; o cartão diz qual modelo a fez e quando.

Um roteiro novo à espera de revisão tem a própria revisão por IA dentro do cartão dele. Aceitar o roteiro leva essa revisão junto.

<a id="narration"></a>
## A revisão da narração

O cartão **Revisão da narração**, sob o player da etapa [Narração](bardo:go/videos/narration) ([mostrar](bardo:show/videos/narration#narration-check)), compara o que se ouve na narração com o roteiro que ela leu. Nenhum modelo de texto lê isso: as palavras são escritas pelo provedor que você escolheu em [Transcrição](ai-providers.md#transcription) e comparadas no seu computador. O cartão diz quem ouviu. Ela encontra:

- palavras do roteiro que **não foram ditas**, ou foram **ditas de outro jeito**;
- palavras **ditas duas vezes**, e palavras que **não estão no roteiro**;
- uma frase **cortada**;
- um **silêncio longo** dentro de uma frase.

Cada nota traz o tempo, o que o roteiro diz e o que se ouviu. **Tocar daqui** começa um segundo antes, e o mesmo botão pausa, para você julgar de ouvido: quem transcreve também ouve errado. Um número, uma abreviação ou uma palavra com hífen escritos de um jeito e falados de outro ("1943", "US$ 5", "Dr.") não viram nota, e um nome escrito de outra forma é só **Leve**.

**Quanto custa.** Uma narração lida por uma voz do Google já foi ouvida, quando o tempo das palavras foi marcado: nada é enviado. Uma feita antes de esta revisão existir, uma lida pela ElevenLabs, uma importada ou uma captura é ouvida uma vez, cobrada pela duração, com o preço e o provedor sob o botão. Uma narração longa vai em partes, e cada parte ouvida fica guardada: uma revisão que para no meio continua dali, e nada é pago duas vezes.

A revisão pertence àquela narração. Gere ou importe outra e o cartão diz **Desatualizada**. Se só o roteiro mudou, a narração continua comparada com o texto que ela leu, e o cartão diz isso.

Para resolver algo, gere a narração de novo ou importe outra gravação: as duas trocam a narração inteira.

<a id="by-itself"></a>
## Revisões que começam sozinhas

Toda revisão fica desligada até você pedir. Marque **Pedir revisão da IA para cada roteiro novo** em **Revisões que começam sozinhas**, nos padrões de produção de um [canal](channels.md#defaults), e cada roteiro escrito para os vídeos dele é revisado quando a escrita termina. **Comparar cada narração nova com o roteiro** faz o mesmo quando uma narração é gerada, importada ou tirada de uma captura. Nas configurações de um vídeo, o mesmo grupo segue o canal ou responde só por aquele vídeo; um vídeo avulso também responde ali.

- O preço entra na estimativa do roteiro ou da narração, então você vê os dois antes de começar.
- Ela só começa quando esse trabalho termina bem, e só se ainda cabe no [teto de gasto](projects.md#mode) do vídeo e no orçamento do provedor que revisa. Quando não cabe, ou quando esse provedor está sem chave, ela não começa, e o cartão diz por quê. Nada é perguntado no meio do seu trabalho, e nem o roteiro nem a narração ficam travados.
- Editar ou aceitar um roteiro não começa nada.
- Um vídeo que o Bardo [adianta](run-ahead.md) também é revisado. Ele não espera pela revisão nem para nas notas: a lista do que você não viu diz quantas estão abertas.

As opções vão com o canal no [arquivo de configurações](backup.md#settings-file), e as revisões de um vídeo com o backup e o pacote dele. Uma versão em outro idioma começa sem nenhuma.
