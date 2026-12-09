---
id: ask-bardo
title: Pergunte ao Bardo
group: getting-started
---

# Pergunte ao Bardo

Escreva uma pergunta no campo do Guia, com as suas palavras, e o Bardo responde a partir deste guia e do que está aberto no app naquele momento: o que fazer, em passos numerados, com **Mostre para mim** nos passos que têm algo para acender. Buscar no guia continua grátis e funciona sem internet. Perguntar é uma chamada paga ao Claude, que só você inicia.

<a id="ask"></a>
## Fazer uma pergunta

1. Aperte **F1**, ou **Ctrl+F1** em qualquer tela menos o editor, ou escolha **Pergunte ao Bardo…** no menu do Guia. O Guia abre com o teclado no campo.
2. Digite algumas palavras ou uma pergunta inteira, como *por que não consigo criar um produto?*. Enquanto você digita, o Bardo lista embaixo do campo as seções do guia que combinam. Isso roda no seu computador e não envia nada.
3. Acima das seções, a linha **Pergunte ao Bardo** mostra o modelo e o máximo que a pergunta pode custar, como *menos de US$ 0,01 · modelo rápido*.
4. Pergunte com **Ctrl+Enter**, clicando na linha, ou indo até ela com ↑ e apertando Enter.

Só Enter nunca pergunta. Enquanto você não mexe nas setas, ele abre a primeira seção da lista, ou uma resposta salva para a mesma pergunta, e qualquer coisa que você digite depois tira o teclado da linha de novo. Uma pergunta paga é sempre um passo que você dá de propósito.

Perguntar precisa da chave do Claude do app ([Suas chaves de API](api-keys.md)). Sem ela, a linha avisa e abre [Configurações › Chaves de API](bardo:go/settings/keys). A chave do Claude própria de um projeto não é usada: a pergunta é sobre o Bardo, não sobre um vídeo, então ela é paga com a chave do app e conta como **Fora de projetos** em [Custos](costs.md#projects). O Bardo responde a uma pergunta por vez, e a linha espera enquanto ele responde.

<a id="price"></a>
## Quanto custa uma pergunta

O preço na linha é um teto, não um palpite. O Bardo monta o pedido que enviaria, conta o tamanho dele e supõe a resposta mais longa que o modelo pode escrever, mais uma segunda chamada para o caso de o modelo pedir para ler mais do guia. O que é cobrado nunca passa disso e costuma ser bem menos, e a resposta mostra o valor real. Quando o orçamento do Claude do app já foi atingido, o Bardo pergunta antes de enviar, como faz com qualquer texto.

<a id="answer"></a>
## A resposta

A resposta abre no Guia como uma página própria:

- uma frase de abertura e **passos numerados**;
- **Mostre para mim** no passo que tem um lugar para abrir ou um controle para acender ([Mostre para mim](#show-me));
- **Do guia**: as seções de onde a resposta saiu, como links;
- quanto custou e o modelo que escreveu, e **Copiar**, que copia a resposta como texto.

O Bardo confere toda resposta antes de mostrar. Uma fonte tem que ser uma seção que ele enviou com a sua pergunta, e um nome em negrito tem que ser um nome que o guia ou o app tem. Por isso uma resposta pode trazer uma destas linhas:

- **O guia não confirma esta resposta**: nenhuma fonte dela se sustentou. Leia como um palpite.
- **Esta resposta cita algo que o guia não tem**: esse nome aparece sem negrito.
- **O guia não cobre isso**: o Bardo não achou de onde responder, e lista as seções mais próximas.
- **O Pergunte ao Bardo só responde como usar o Bardo**: a pergunta era sobre outra coisa.

Quando a pergunta não está clara, o Bardo devolve outra pergunta em vez de responder. Essa devolução é paga como uma resposta; responda no campo embaixo dela.

Enquanto o Bardo lê o guia, **Parar** desiste da pergunta. Uma pergunta que falha diz por quê, com **Tentar de novo**, que continua do que já foi pago.

<a id="show-me"></a>
## Mostre para mim

**Mostre para mim** abre o lugar do passo e acende o controle, ao lado de um cartão que repete o passo e oferece **Voltar à resposta**. O cartão não prende nada: clique em qualquer lugar ou aperte Esc para fechar, ou clique no controle aceso para usá-lo.

O lugar é conferido na hora do clique. Se ele precisa de um projeto ou de um vídeo e não há nenhum aberto, continua fechado: o cartão diz por quê e se oferece para mostrar onde resolver, como o seletor de projetos. **Voltar à resposta** continua nesse cartão também.

<a id="follow-up"></a>
## Continuar a conversa

O campo embaixo de uma resposta aceita uma continuação, como *e depois disso?*. Ela é uma pergunta à parte, com preço próprio no botão. Envie com **Ctrl+Enter** ou pelo botão; só Enter não envia nada. Uma conversa tem até 10 perguntas, e depois disso **Nova pergunta** começa outra.

<a id="your-questions"></a>
## Suas perguntas

As respostas ficam salvas neste computador e aparecem em **Suas perguntas**, no alto do sumário do Guia, da mais recente para a mais antiga. Abrir uma não custa nada. Digitar uma pergunta que você já fez lista a resposta salva primeiro, acima da linha Pergunte ao Bardo.

- **Excluir**, embaixo de uma conversa, remove a conversa, e **Limpar minhas perguntas** remove todas. Os dois perguntam antes.
- As últimas 50 conversas são mantidas.
- Uma resposta escrita por outra versão do Bardo avisa isso, já que o Bardo pode ter mudado, e oferece **Perguntar de novo**, que põe a pergunta de volta no campo para você perguntar outra vez.
- Depois de uma atualização, um **Mostre para mim** ou uma fonte cujo lugar ou seção não existe mais aparece como texto simples.

<a id="model"></a>
## O modelo que responde

A escolha fica em [Configurações › Aparência](bardo:go/settings/appearance), em **Pergunte ao Bardo** ([mostrar](bardo:show/settings/appearance#appearance-help-model)):

- **Modelo rápido** (o padrão): responde em poucos segundos e custa o mínimo.
- **Modelo principal**: o modelo com que o resto do Bardo escreve. Mais lento, e custa várias vezes mais; use quando o modelo rápido errar uma pergunta.

<a id="sent"></a>
## O que uma pergunta envia

Nada é enviado enquanto você digita. Quando você pergunta, o Bardo envia ao Claude, da Anthropic:

- a sua pergunta como você digitou e, numa continuação, as perguntas e respostas anteriores da mesma conversa;
- trechos deste guia e o sumário dele;
- a situação: a versão e o idioma do Bardo, o lugar de onde você perguntou, o nome do projeto aberto e quantos canais, vídeos, produtos, narradores, personagens e modelos ele tem, o título do vídeo aberto, o tipo dele e o estado das etapas, quais provedores têm chave salva e quais redes têm conta conectada, quantas tarefas estão rodando e de que tipo foram as últimas falhas, e se um orçamento ou um teto de gasto foi atingido.

Ele nunca acrescenta uma chave, um roteiro, o texto de uma narração, um prompt, o briefing ou a ficha de um produto, um arquivo ou o caminho dele, os detalhes de uma falha, nem nada lido do YouTube ou de outra rede. Uma chave salva que apareça no que você digitou é mascarada antes de ir. A [Política de privacidade](privacy.md#ask-bardo) diz o mesmo.
