---
id: custom-scene-settings
title: Cenas livres
group: reference
place: settings/custom-scenes
tour: custom-scene-settings
---

# Cenas livres

Uma [cena livre](scenes.md#custom) é um desenho que se move, escrito para uma cena por um modelo e filmado por um navegador deste computador. [Configurações › Cenas livres](bardo:go/settings/custom-scenes) mostra quais navegadores conseguem fazer isso e escolhe o que faz. Testar e filmar é grátis. Quem escreve as cenas é uma escolha à parte, **Escrita de cenas**, em [Configurações › Quem faz o trabalho](ai-providers.md#scene-writing). [Mostre para mim](bardo:tour/custom-scene-settings).

<a id="browsers"></a>
## Os navegadores deste computador

O Bardo procura Edge, Chrome, Brave e Helium nos lugares de costume. Ele abre o navegador sem aparecer, com um perfil vazio feito para a ocasião e removido depois: nenhuma das suas abas, contas ou histórico está ali, e um navegador que você tem aberto não é tocado. A página não tem scripts nem rede. Nenhuma porta é aberta, e nada é enviado a lugar nenhum.

Um navegador só filma depois de passar em um teste. O Bardo faz com que ele filme uma página conhecida e compara as imagens, depois confere que nada no navegador alcança a rede. Cada navegador encontrado mostra **Passou**, com a versão dele, ou **Não passou**, com o que falhou:

| O que aparece | O que fazer |
| --- | --- |
| Não iniciou | O isolamento dele pode estar bloqueado neste computador. O Bardo nunca o desliga: atualize o navegador ou use outro |
| Não deixou o Bardo controlá-lo | Algumas empresas desligam a depuração remota por política. Use outro navegador ou fale com quem cuida do computador |
| Não abriu nenhuma página que responda, desenhou a página de teste errado ou demorou demais | Atualize-o, feche o que pesa no computador e teste de novo |
| Não foi possível mantê-lo fora da rede | Use outro navegador: o Bardo nunca filma com este |
| O Opera fica de fora | Às vezes ele perde parte de um desenho em movimento. Use outro navegador |

**Quando nenhum passa**, **Livre** continua em **O que mostra**, mas não pode ser escolhida e diz por quê. As cenas já feitas continuam tocando e o vídeo ainda renderiza: um clipe que não dá para filmar de novo pode ser mantido como está. Atualize o Edge, ou instale o Chrome, e teste de novo.

<a id="test"></a>
## Testar de novo

O teste roda sozinho na primeira vez que o Bardo precisa de um navegador depois de aberto, e quando você abre esta página. **Testar de novo** ([mostrar](bardo:show/settings/custom-scenes#settings-browser-test)) o roda em todos os navegadores encontrados: depois de uma atualização, de instalar outro ou de uma política mudar. Leva até um minuto por navegador. Um navegador que foi atualizado é testado de novo antes de filmar; os clipes já feitos ficam como estão.

<a id="choice"></a>
## Qual deles filma

**Filmar com** começa em **Automático**: o primeiro que passar, na ordem Edge, Chrome, Brave, Helium. Se um deixa de passar, o próximo toma o lugar dele. Escolha um navegador e só ele filma: quando ele deixa de passar, a filmagem para e avisa, e o Bardo nunca põe outro no lugar. A página também avisa quando o escolhido não passou e outro passou: escolha **Automático** ou esse outro.

**Usar outro…** escolhe o programa de qualquer outro navegador feito com o Chromium. Ele é testado como os outros.

A escolha e os resultados são deste computador: nunca vão para o [arquivo de configurações](backup.md#settings-file), um backup ou um pacote de projeto.
