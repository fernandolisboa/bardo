---
id: ai-reviews
title: Revisões por IA do seu trabalho
group: production
---

# Revisões por IA do seu trabalho

O Bardo pode pedir que um modelo leia o que foi feito para um vídeo e diga o que deixaria aquilo melhor. É mais uma opinião, do modelo da sua [revisão por IA](ai-providers.md#checks): ela não muda nada, não trava nada e não começa nada pago. Você lê cada nota e decide.

Hoje ela lê o **roteiro**, na etapa [Roteiro](bardo:go/videos/script), e os **textos do post**, na etapa [Publicar](bardo:go/videos/publish). Quem confere fatos são outras: a [checagem do dossiê](script.md#dossier-check) e a [checagem de afirmações](script.md#claims) de um anúncio.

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

<a id="post-texts"></a>
## A revisão dos textos do post

**Pedir revisão da IA**, na seção **Revisão dos textos do post**, sob os campos de uma rede ([mostrar](bardo:show/videos/publish#publish-texts-check)), lê em um só pedido tudo o que acompanha o vídeo no post: o título, a descrição e as tags de cada rede, o texto da [miniatura](uploading.md#thumbnail) com a imagem dela, e os [capítulos](uploading.md#chapters). Junto vai o que é dito no vídeo. Só é lido o que existe, e a seção lista o que será lido. O modelo procura:

- um título ou uma miniatura que promete o que o vídeo não entrega;
- título e miniatura que dizem a mesma coisa;
- uma primeira linha que desperdiça o que a rede mostra antes do *mais*;
- tags que não são sobre o vídeo;
- um capítulo com nome de outra coisa que não o que é dito ali;
- um tom que não combina com a rede;
- erros de ortografia, gramática ou escolha de palavras;
- texto de miniatura difícil de ler em tamanho pequeno.

Ela não julga tamanho nem quantidade de tags, que o Bardo já conta, nem as afirmações de um anúncio, que têm [a própria checagem](uploading.md#ad-review), nem as políticas das redes. Os créditos, o rodapé e o aviso de IA que o Bardo acrescenta não são lidos.

Cada nota fica onde está o texto dela: sob os campos da rede, no cartão da miniatura ou sob os capítulos. Uma nota sobre todos os textos juntos aparece sob cada rede, com um título próprio, e fica desatualizada quando qualquer um deles muda. **Editar** leva ao campo, e **Dispensar** tira a nota da frente. Nada é reescrito por você. As [revisões de exportação e de envio](uploading.md#review) dizem quantas notas estão abertas; elas não esperam por isso, e não há nada para marcar.

**Só fica desatualizado o que você muda.** Edite a legenda do TikTok e as notas do YouTube continuam valendo. A miniatura é lida junto com o título do YouTube, então mudar esse título deixa as duas desatualizadas. Mudar o que é dito no vídeo deixa todas desatualizadas. Pedir outra revisão lê todos os textos de novo.

A revisão lê os textos como estão salvos. Quando quem revisa é o [plano Google AI](google-plan.md), o texto da miniatura é lido sem a imagem, porque esse plano não recebe imagens, e a seção diz isso.

Para um lote de cortes, um botão só revisa os textos de todos: veja [Agendar os posts de todos](highlights.md#posting).

<a id="by-itself"></a>
## Revisões que começam sozinhas

Toda revisão fica desligada até você pedir. Marque **Pedir revisão da IA para cada roteiro novo** em **Revisões que começam sozinhas**, nos padrões de produção de um [canal](channels.md#defaults), e cada roteiro escrito para os vídeos dele é revisado quando a escrita termina. **Pedir revisão da IA para cada novo conjunto de textos do post** faz o mesmo quando o Bardo escreve os metadados de um vídeo. Nas configurações de um vídeo, o mesmo grupo segue o canal ou responde só por aquele vídeo; um vídeo avulso também responde ali.

- O preço entra na estimativa do roteiro ou dos metadados, então você vê os dois antes de começar.
- Ela só começa quando a escrita termina bem, e só se ainda cabe no [teto de gasto](projects.md#mode) do vídeo e no orçamento do provedor que revisa. Quando não cabe, ou quando esse provedor está sem chave, ela não começa, e o cartão diz por quê. Nada é perguntado no meio do seu trabalho, e nem o roteiro nem os textos ficam travados.
- Editar ou aceitar um roteiro não começa nada, e editar um post, uma miniatura ou um capítulo também não.
- O roteiro de um vídeo que o Bardo [adianta](run-ahead.md) também é revisado. O Bardo não espera pela revisão nem para nas notas: a lista do que você não viu diz quantas estão abertas.

As opções vão com o canal no [arquivo de configurações](backup.md#settings-file), e as revisões de um vídeo com o backup e o pacote dele. Uma versão em outro idioma começa sem nenhuma.
