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

- **Chaves de API**: o motor de decisão e uma chave por provedor de IA, guardada no Gerenciador de Credenciais do Windows. Veja [Suas chaves de API](api-keys.md).
- **Redes**: os apps com que o Bardo entra no YouTube, no Instagram e no TikTok. Veja [Credenciais de app das redes](app-credentials.md).
- **Publicação**: se os Reels agendados saem com o Bardo fechado. Veja [Publicar com o Bardo fechado](background-agent.md).
- **Aparência**: o layout, o tema, o idioma da interface, onde o chat da cena abre, os tours guiados e o modelo que responde ao Pergunte ao Bardo, abaixo.
- **Métricas**: quando os números dos seus posts sincronizam sozinhos. Veja [Sincronizar métricas](metrics-sync.md).
- **Armazenamento**: a pasta base, onde os projetos novos ganham a pasta deles. Veja [Armazenamento](storage.md).
- **Backup**: o backup do seu trabalho, os backups automáticos semanais e a restauração. Veja [Backup e restauração](backup.md).
- **Sobre**: a versão do Bardo, as atualizações, o FFmpeg que vem com ele, os avisos de terceiros e a exportação de diagnóstico. Veja [Sobre o Bardo](about.md).

Cada aba tem o próprio tour: **Tour desta tela** no cabeçalho, ou Shift+F1, começa o da aba em que você está.

<a id="layout"></a>
## Layout

O layout decide onde cada tela coloca as suas partes; as telas fazem as mesmas coisas em todo layout.

- **Workspace**: barra lateral por pilar, e cartões com os detalhes ao lado.
- **Studio**: mais denso, com abas no topo, tabelas com os detalhes embaixo e uma barra de status.

Trocar mantém a tela e a seleção em que você está, e um tour em andamento continua no novo layout.

A janela do Bardo vai até 640 × 600, metade de uma tela de notebook em escala de 150 %, para caber ao lado de outra janela. Numa janela estreita as telas abrem espaço em vez de cortar algo: a barra lateral do Workspace vira uma coluna de ícones (aponte para um para ver o nome), as colunas ao lado da tela estreitam e os resumos ao lado dela passam para baixo, o painel Tarefas abre por cima da tela em vez de ao lado, e as abas do Studio passam para mais linhas, um pilar de cada vez, toda aba inteira. O editor funciona em qualquer largura: numa janela estreita as abas do painel de cenas e mídia, as ferramentas e os controles de reprodução passam para mais linhas, mas a imagem tem mais espaço numa janela larga.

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

Os temas de terminal desenham tudo numa fonte monoespaçada, com cantos retos. **Sempre o mesmo tema** ([mostrar](bardo:show/settings/appearance#appearance-theme)) fica com o que você clicar.

<a id="language"></a>
## Idioma da interface

O idioma da interface define as palavras do próprio Bardo: as telas, as mensagens e este guia. Num perfil novo ele segue o Windows quando o Windows está em português, e fica em inglês nos outros casos. Ele não muda o que o Claude escreve para um canal: isso segue o idioma do próprio canal, definido em [Canais](channels.md#market).

<a id="chat-placement"></a>
## Chat da cena

Onde **Ajustar com IA** abre o [chat da cena](scenes.md#chat), nas etapas Cenas e Clipes:

- **Ao lado da cena** (o padrão): nos detalhes da cena, sob a imagem ou o clipe, para o que está sendo mudado ficar à vista.
- **Embaixo**: um painel sob as cenas, da largura da tela, com uma imagem da cena à esquerda. Arraste a borda de cima para deixá-lo mais alto ou mais baixo; **Voltar para a cena** o fecha.
- **Flutuante**: uma caixa sobre a tela ao lado da cena escolhida, que se move com a sua escolha. Arraste a barra de cima para pô-la onde quiser: aí ela fica ali enquanto você escolhe outras cenas, até você fechá-la.

Embaixo e flutuante, o chat acompanha a cena que você escolhe, então escolher outra cena mostra o chat dela. O cabeçalho do chat tem a mesma escolha, no menu ao lado de **Voltar para a cena**, e qualquer um dos dois lugares salva a escolha no seu perfil. Numa janela pequena (com menos de 960 pixels de largura ou 700 de altura) o painel e a caixa cobririam as cenas, então o chat aparece ao lado da cena e avisa; aumentar a janela o põe de volta onde você escolheu.

<a id="tours"></a>
## Tours guiados

Cada tela, etapa e aba das Configurações tem o próprio tour, que nunca começa sozinho. **Oferecer tours em telas novas** marca o **Tour desta tela** de uma tela como **Novo** até você fazer ou pular o tour dela; desligado, a marca não aparece e o botão continua. **Reiniciar tours**, no menu Guia, mostra todos os tours como nunca vistos e oferece o tour de boas-vindas de novo. Numa janela estreita, os botões de tour e as marcas deles passam para baixo do título da tela em vez de encurtá-lo.

<a id="help-model"></a>
## Modelo do Pergunte ao Bardo

Qual modelo do Claude responde às perguntas que você faz no Guia ([Pergunte ao Bardo](ask-bardo.md)):

- **Modelo rápido** (o padrão): responde em poucos segundos e custa o mínimo. Ele lê o guia e aponta, o que basta para a maioria das perguntas.
- **Modelo principal**: o modelo com que o resto do Bardo escreve. Mais lento, e custa várias vezes mais; use quando o modelo rápido errar uma pergunta.

A linha Pergunte ao Bardo, no Guia, diz o modelo e mostra o máximo que uma pergunta pode custar antes de você perguntar. A escolha fica salva no seu perfil e viaja num [arquivo de configurações](backup.md#settings-file) com as suas outras preferências.
