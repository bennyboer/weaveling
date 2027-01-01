masthead-all-projects = Todos os projetos
masthead-views = Visualizações
view-write = Escrever
view-read = Ler
view-board = Quadro
view-outline = Estrutura
view-ideas = Ideias
view-comments = Comentários
status-bar = Status

theme = Tema
theme-light = Claro
theme-system = Seguir o sistema
theme-dark = Escuro

language = Idioma
masthead-more = Mais
masthead-this-project = Este projeto
demo-note-label = Sobre esta demo
demo-note-title = Demo
demo-note = Seu trabalho fica só neste navegador. Não use a demo para trabalho de verdade.
demo-note-link = Ir para weaveling.de
demo-note-afresh = Começar de novo
demo-note-afresh-asked = Apagar todo o seu trabalho na demo e começar de novo?
demo-note-hide = Ocultar
demo-note-show = Mostrar o aviso sobre a demo
language-machine-translated = { $language } (tradução automática)

workspace-heading = Seus projetos
workspace-tagline = Traga para nós suas pequenas e frágeis ideias de histórias, e ajudaremos você a tecê-las até virarem uma grande epopeia.
loading = Carregando…
workspace-empty = Nenhum projeto ainda. Toda epopeia começa como uma pequena bagunça.
workspace-trash-link = Lixeira, { $count } { $count ->
        [one] projeto
       *[other] projetos
    }

new-project-working-title = Um título provisório…
new-project-create = Criar
new-project-dialog = Novo projeto
new-project-confirm = Criar projeto
new-project-setting-up = Preparando seu projeto…

project-more-actions = Mais ações
project-rename = Renomear
project-trash = Mover para a lixeira
project-rename-save = Salvar
project-rename-cancel = Cancelar

trash-project-dialog = Mover este projeto para a lixeira?
trash-project-fate = “{ $name }” pode ser restaurado da lixeira por 30 dias. Depois disso, será apagado para sempre.
trash-project-confirm = Mover para a lixeira
trash-heading = Lixeira
trash-empty = A lixeira está vazia.
trash-kept-until = Pode ser restaurado até { $moment }
trash-gone-soon = { $days ->
        [one] Some para sempre em 1 dia
       *[other] Some para sempre em { $days } dias
    }
trash-restore = Restaurar
project-trash-lead = Cenas e ideias excluídas deste projeto ficam aqui por 30 dias. Depois disso, são apagadas para sempre.
project-trash-link = Lixeira, { $count } { $count ->
        [one] item excluído
       *[other] itens excluídos
    }
trashed-kind-scene = Cena
trashed-kind-idea = Ideia
trashed-kind-comment = Comentário
trashed-comment-untitled = Um comentário sem texto
trashed-within-reading-copy = Em “{ $copy }”
trashed-within-comment = Uma resposta
trashed-taken-along-comment = { $count ->
        [one] 1 resposta
       *[other] { $count } respostas
    }
trashed-private = Só você
trashed-by = Excluída por { $who }
trash-delete-now = Excluir agora
asked-delete-now = Excluir para sempre?
asked-delete-now-told = “{ $title }” será apagada para sempre. Isso não pode ser desfeito.


details-title = Título
details-work-language = Idioma da obra
details-work-language-unset = Não definido
details-work-language-hint = O idioma em que sua obra é escrita. A hifenização e as aspas seguem esse idioma.
details-quotation = Aspas
details-quotation-as-the-language-has-it = O padrão do idioma, { $marks }
details-quotation-hint = Os sinais colocados em volta dos diálogos quando você digita ".
details-description = Descrição
details-description-placeholder = Do que trata a obra, em poucas linhas. Opcional.

work-language-de = Alemão (Deutsch)
work-language-en = Inglês (English)
work-language-fr = Francês (Français)
work-language-es = Espanhol (Español)
work-language-it = Italiano
work-language-nl = Holandês (Nederlands)
work-language-pt = Português
work-language-pl = Polonês (Polski)
work-language-sv = Sueco (Svenska)
work-language-da = Dinamarquês (Dansk)
work-language-nb = Norueguês (Norsk)
work-language-fi = Finlandês (Suomi)
work-language-cs = Tcheco (Čeština)

project-details = Detalhes do projeto
project-details-save = Salvar
project-details-changing-the-marks = Trocar as aspas de { $from } para { $to } as reescreve em todas as cenas da obra. Numa obra longa, isso leva um tempo.
project-details-back = Voltar
project-details-change-the-marks = Trocar as aspas

restyling = Reescrevendo as aspas
restyling-waiting = Reescrevendo as aspas…
restyling-running = Reescrevendo as aspas: { $done } de { $total } { $total ->
        [one] cena
       *[other] cenas
    }.
restyling-finished = Todas as cenas agora usam { $marks }.
restyling-close = Fechar

problem-not-found =
    { $subject ->
        [account] Essa conta não existe mais.
        [appearances] Essas aparições não existem mais.
        [board] Esse quadro não existe mais.
        [comment] Esse comentário não existe mais.
        [idea] Essa ideia não existe mais.
        [outline] Essa estrutura não existe mais.
        [project] Esse projeto não existe mais.
        [refusal] Essa recusa não existe mais.
        [scene] Essa cena não existe mais.
        [word-counts] Essas contagens de palavras não existem mais.
        [work] Essa obra não existe mais.
        [copy] Essa cópia de leitura não existe mais.
       *[other] Isso não existe mais.
    }
problem-outdated =
    { $subject ->
        [appearances] Estas aparições foram alteradas por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
        [board] Este quadro foi alterado por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
        [idea] Esta ideia foi alterada por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
        [outline] Esta estrutura foi alterada por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
        [project] Este projeto foi alterado por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
        [refusal] Esta recusa foi alterada por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
        [scene] Esta cena foi alterada por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
        [word-counts] Estas contagens de palavras foram alteradas por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
       *[other] Isso foi alterado por outra pessoa nesse meio-tempo. Feche isto e abra de novo para ver a versão mais recente.
    }
problem-overtaken = Outra pessoa alterou isso nesse meio-tempo, então não foi possível fazer.
problem-offline = Não foi possível acessar o servidor. Tente de novo em instantes.
problem-unexpected = Algo inesperado deu errado. Tente de novo.
problem-dismiss = Dispensar

refused-project-id-invalid = Isso não é um ID de projeto válido.
refused-project-name-blank = Um projeto precisa de um título.
refused-project-name-control-character = Um título não pode conter caracteres de controle.
refused-project-name-too-long = Um título pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-project-not-yet-open = Seu projeto foi criado, mas ainda não pode ser aberto. Ele vai aparecer na sua lista em instantes.
refused-work-language-not-a-tag = “{ $tag }” não é uma etiqueta de idioma como “de”, “en” ou “en-GB”.
refused-quotation-marks-unknown = O Weaveling não conhece as aspas “{ $name }”.
refused-project-description-control-character = Uma descrição não pode conter caracteres de controle além de quebras de linha.
refused-project-description-too-long = Uma descrição pode ter no máximo { $max } caracteres; esta tem { $actual }.
refused-project-trashed = Este projeto foi movido para a lixeira nesse meio-tempo.
refused-project-not-trashed = Este projeto não está na lixeira.
refused-not-an-owner = Só quem é dono deste projeto pode fazer isso.
refused-last-owner = Um projeto mantém pelo menos uma pessoa como dona. Torne outra pessoa dona primeiro.
refused-not-a-member = Essa pessoa não é membro deste projeto.
refused-role-unknown = Esse papel não existe em um projeto.
refused-nobody-invited = Digite um endereço ou escolha alguém para convidar.
refused-too-many-invited = É possível convidar no máximo { $max } pessoas de uma vez.
refused-channel-not-offered = Esse tipo de aviso não chega por esse meio.
refused-member-leaving = Esta conta está prestes a ser excluída, então o papel dela não pode ser alterado.
refused-not-an-author = Só quem escreve neste projeto pode fazer isso.
refused-reading-copy-moment-unreadable = Não foi possível ler essa data.
refused-reading-copy-not-yours = Só quem fez esta cópia, ou um dono do projeto, pode alterá-la.
refused-reading-copy-name-blank = Uma cópia precisa de um nome.
refused-reading-copy-name-control-character = O nome de uma cópia não pode conter caracteres de controle.
refused-reading-copy-name-too-long = O nome de uma cópia pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-reading-copy-outside-the-work = O que você escolheu compartilhar não está mais na obra, ou termina antes de começar.
refused-reading-copy-open-beyond-deletion = Uma cópia não pode continuar aberta depois de apagada.
refused-reading-copy-times-earlier = As datas de uma cópia só podem ir para mais tarde.
refused-comment-text-blank = Um comentário precisa de algumas palavras.
refused-comment-text-control-character = Um comentário não pode conter caracteres de controle.
refused-comment-text-too-long = Um comentário pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-comment-text-link-unsafe = Um link só pode levar a uma página da web ou a um endereço de e-mail.
refused-comment-passage-empty = Selecione pelo menos um caractere do texto para comentar.
refused-comment-text-link-too-long = Um link pode ter no máximo { $max } caracteres.
refused-comment-text-too-many-mentions = Um comentário pode mencionar no máximo { $max } pessoas.
refused-comment-passage-too-long = Este trecho é longo demais. Selecione no máximo { $max } caracteres.
refused-comment-passage-too-deep = Este trecho está fundo demais no texto. Não dá para apontar para ele.
refused-comment-not-yours = Só quem escreveu este comentário pode alterá-lo.
refused-comment-too-many-counted = No máximo { $max } são pedidos de uma vez.
refused-comment-place-unnamed = Os comentários são pedidos sobre cópias de leitura, num projeto, sobre cenas ou sobre seções, apenas um deles.
refused-comment-status-unknown = Os comentários estão pendentes ou feitos; nada mais é pedido.
refused-comment-seen-by-unknown = Os comentários são vistos pelos leitores ou pelos membros; nada mais é pedido.
refused-comment-within-no-project = Comentários de uma parte da obra são pedidos em um projeto. Falta o projeto.
refused-comment-order-unknown = Os comentários são listados do mais antigo ou do mais recente primeiro.
refused-comment-subject-unknown = Os comentários são dados sobre cópias de leitura.
refused-comment-place-unknown = Um lugar no texto é uma cena ou uma seção.
refused-comment-giver-unknown = Os comentários são dados localmente ou por uma conta.
refused-comment-reading-copy-closed = Esta cópia de leitura está fechada, não é mais possível comentar nela.
refused-comment-reading-copy-unknown = Esta cópia de leitura ainda está sendo preparada. Tente de novo em instantes.
refused-comment-marked-by-authors = Somente quem escreve ou é dono do projeto marca comentários como feitos.
refused-comment-for-the-readers-by-authors = Só os autores e proprietários do projeto escrevem comentários para os leitores.
refused-comment-only-me-by-members = Só os membros do projeto escrevem comentários só para si.
refused-comment-no-readers-there = Só os membros veem aquilo de que este comentário trata. Então ele não pode ser para os leitores.
refused-comment-reply-not-marked = Uma resposta nunca é marcada como feita; marque o comentário a que ela responde.
refused-comment-replied-to-by-others = Outra pessoa respondeu a este comentário, então quem o vê não muda mais.
refused-comment-reply-follows-its-thread = Uma resposta é vista por quem vê o comentário. Ela só muda com ele.
refused-comment-mention-unknown = Só é possível mencionar alguém do projeto.
refused-guests-purpose-blank = Diga para que serve o link.
refused-guests-purpose-too-long = Para que serve o link pode ter no máximo { $max } caracteres.
refused-guests-purpose-control-character = Para que serve o link precisa caber em uma linha.
refused-guests-password-blank = A senha precisa dizer alguma coisa.
refused-guests-password-too-long = A senha pode ter no máximo { $max } caracteres.
refused-guests-nobody-may-join = Pelo menos uma pessoa precisa poder entrar pelo link.
refused-guests-too-many-people = É possível convidar no máximo { $max } pessoas de uma vez.
refused-guests-not-for-an-address = Só um link feito para um endereço de e-mail pode ser enviado por e-mail.
refused-guests-subject-closed = Esta cópia está fechada, então ninguém poderia entrar por um link novo.
refused-guests-invitations-for-authors = Só os proprietários e autores do projeto o compartilham por links.
refused-guests-name-blank = Informe o nome que os autores verão.
refused-guests-name-too-long = O nome pode ter no máximo { $max } caracteres.
refused-guests-name-control-character = O nome precisa caber em uma linha.
refused-guests-email-invalid = Isso não parece um endereço de e-mail.
refused-blocks-for-accounts = Só uma conta conectada pode fazer isso.
refused-blocks-email-invalid = Isso não parece um endereço de e-mail.
refused-blocks-tries-held-back = Um link já foi pedido várias vezes para este endereço. Tente de novo em alguns minutos.
refused-blocks-not-blockable = Isso não pode ser bloqueado: um projeto só de convidar você, esta instância só de enviar e-mails.
refused-guests-password-wrong = Essa senha não confere.
refused-guests-tries-held-back = Tentativas demais. Tente de novo em alguns minutos.
refused-guests-invitation-full = Todos para quem este link foi feito já entraram.
refused-guests-already-member = Você já é membro deste projeto, então lê lá.
refused-guests-shut-out = Os autores fecharam isto para você.
refused-guests-no-session = Siga seu próprio link para entrar de novo.
refused-board-id-invalid = Isso não é um ID de quadro válido.
refused-idea-already-pinned = Esta ideia já está no quadro.
refused-idea-not-pinned = Esta ideia não está no quadro.
refused-card-shapeless = Um cartão precisa de largura e altura.
refused-card-out-of-reach = Um cartão não pode ir tão longe nem ficar tão grande.
refused-board-discarded = Este quadro foi descartado nesse meio-tempo.
refused-idea-id-invalid = Isso não é um ID de ideia válido.
refused-idea-title-control-character = O título de uma ideia não pode conter caracteres de controle.
refused-idea-title-too-long = O título de uma ideia pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-idea-in-the-trash = Esta ideia está na lixeira. Restaure-a primeiro.
refused-idea-not-in-the-trash = Esta ideia não está mais na lixeira.
refused-scene-in-the-trash = Esta cena está na lixeira. Restaure-a primeiro.
refused-scene-not-in-the-trash = Esta cena não está mais na lixeira.
refused-outline-id-invalid = Isso não é um ID de estrutura válido.
refused-section-title-control-character = O título de uma seção não pode conter caracteres de controle.
refused-section-title-too-long = O título de uma seção pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-outline-holds-no-such-kind = Uma estrutura contém cenas e ideias, e nada mais.
refused-section-not-found = Esta seção não está mais na estrutura.
refused-section-would-contain-itself = Uma seção não pode ser movida para dentro de si mesma.
refused-section-neighbour-not-found = O item depois do qual isto deveria ficar não existe mais.
refused-section-already-there = Esta seção já está na estrutura.
refused-section-not-removed = Esta seção não pode mais ser restaurada.
refused-not-in-the-outline = Isto não está na estrutura.
refused-outline-discarded = Esta estrutura foi descartada nesse meio-tempo.
refused-scene-id-invalid = Isso não é um ID de cena válido.
refused-scene-title-control-character = O título de uma cena não pode conter caracteres de controle.
refused-scene-title-too-long = O título de uma cena pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-quotation-never-restyled = As aspas desta obra nunca foram reescritas.

untitled = Sem título
board = Quadro
board-not-on-it = Fora do quadro · { $count }
board-waiting = Ideias fora do quadro
board-every-idea-pinned = Todas as ideias estão no quadro.
board-how-to-pin = Clique numa ideia para fixá-la onde houver espaço.
board-pin = Fixar { $idea }
board-actions = Ações para { $idea }
board-rename = Renomear { $idea }
board-open = Abrir { $idea }
board-unpin = Tirar { $idea } do quadro
idea-asked = Qual é a ideia?
board-zoom = Zoom
board-zoom-out = Diminuir o zoom
board-zoom-reset = Redefinir o zoom
board-zoom-in = Aumentar o zoom
tray = Bandeja
inspector = Inspetor
inspector-idea-name = Nome da ideia
inspector-appears-in = Aparece em
inspector-appears-nowhere = Ainda não está na obra. Nenhuma seção ou cena a usa.
board-resize =
    { $side ->
        [top] Redimensionar { $idea } por cima
        [bottom] Redimensionar { $idea } por baixo
        [left] Redimensionar { $idea } pela esquerda
        [right] Redimensionar { $idea } pela direita
        [top-left] Redimensionar { $idea } pelo canto superior esquerdo
        [top-right] Redimensionar { $idea } pelo canto superior direito
        [bottom-left] Redimensionar { $idea } pelo canto inferior esquerdo
        [bottom-right] Redimensionar { $idea } pelo canto inferior direito
       *[other] Redimensionar { $idea }
    }
drawer-close =
    { $drawer ->
        [tray] Fechar a bandeja
        [contents] Fechar o sumário
        [comments] Fechar os comentários
       *[other] Fechar
    }
drawer-resize =
    { $drawer ->
        [tray] Redimensionar a bandeja
        [contents] Redimensionar o sumário
        [comments] Redimensionar os comentários
       *[other] Redimensionar
    }

scene-empty = Vazia
outline-manuscript = Manuscrito
outline-the-manuscript = O manuscrito
outline-nothing-yet = Ainda não há nada na obra. Adicione uma seção para começar.
outline-add-section = Adicionar uma seção
outline-not-in-the-work = Fora da obra · { $count }
outline-scenes = Cenas
outline-ideas = Ideias
outline-fold = Recolher { $section }
outline-section = Seção { $section }
outline-actions = Ações para { $section }
outline-move = Mover { $section }
outline-move-earlier = Adiantar { $section }
outline-move-later = Atrasar { $section }
outline-promote = Subir { $section } um nível
outline-demote = Descer { $section } um nível
outline-write-in = Escrever em { $section }
outline-remove = Remover { $section }
outline-take-out = Tirar { $name } da obra
outline-scenes-waiting = Cenas fora da obra
outline-every-scene-placed = Cada cena tem seu lugar na obra.
outline-ideas-waiting = Ideias fora da obra
outline-place = Posicionar { $name }
outline-how-to-place = Arraste-a para uma seção, ou clique nela e depois clique onde ela deve ficar. Uma cena passa a fazer parte da obra. Uma ideia vira uma nota ao lado.
renamed-meanwhile = Renomeado nesse meio-tempo
renamed-meanwhile-told = Enquanto você editava este título, outra pessoa o renomeou para “{ $theirs }”. O seu é “{ $mine }”.
renamed-meanwhile-theirs = Ficar com o dela
renamed-meanwhile-mine = Manter o meu

ideas = Ideias
ideas-capture = Anotar
ideas-empty = Ainda não há ideias. Lance uma ideia e veja aonde ela leva.
idea-opening = Abrindo…

work = A obra
writing-sides = Lados da obra
writing-side-work = A obra
writing-side-loose = Fora da obra
writing-every-scene-placed = Todas as cenas estão na obra.
heading-untitled = Seção sem título
heading-first = A primeira seção da sua obra
heading-next = Uma nova seção
scene-invitation = Uma cena vazia. Comece a escrever…
scene-text = Texto da cena
scene-next = Uma nova cena
scene-an-empty-one = Uma cena vazia
status-focus = Modo foco
status-focus-hint = Modo foco (Ctrl+Shift+F)
undo-hint = Desfazer (Ctrl+Z)
redo-hint = Refazer (Ctrl+Y)
status-more = Mais
writing-settings = Configurações de escrita
count-whole-work = Contar a obra toda
count-section = Contar a seção em que você escreve
count-section-shown = Contar a seção exibida
digit-group = { "." }
words =
    { $count ->
        [one] { $shown } palavra
       *[other] { $shown } palavras
    }
words-not-in-the-work = { $words } fora da obra
words-in-the-work = { $words } na obra
words-in-section = { $words } em “{ $section }”
words-in-this-section = { $words } nesta seção
saving = Salvando…
all-saved = Tudo salvo
setting-spelling = Verificar ortografia
setting-spelling-hint = Sublinha as palavras que o dicionário do navegador não conhece.
setting-justified = Texto justificado
setting-justified-hint = Alinha as linhas dos dois lados como uma página impressa, hifenizando as palavras no idioma da obra.
setting-typewriter = Rolagem de máquina de escrever
setting-typewriter-hint = Mantém a linha em que você escreve no meio da janela.
settings-close = Fechar
contents = Sumário
this-scene = Esta cena
where-you-are = Onde você está
path = Caminho
path-home = Início
path-fold = O resto do caminho
section-shown = Seção exibida
section-shown-whole-work = A obra inteira
path-invitation = Convite
path-missing = Não encontrado
quiet-rearranged = Outra pessoa reorganizou a obra em torno de “{ $section }”.
quiet-removed = Outra pessoa removeu “{ $section }”.
quiet-overtaken = Outra pessoa alterou a obra nesse meio-tempo, então não foi possível fazer. Agora você vê a versão atual.
going-back = Voltar para onde você parou

move-scene = Mover a cena
drag-to-move = Arraste para mover
scene-actions = Ações da cena
menu-rename = Renomear
menu-take-out = Tirar da obra
menu-bring-in = Levar para a obra…
menu-share-copy = Compartilhar…
menu-delete-scene = Excluir a cena
section-actions = Ações da seção
menu-nest = Aninhar sob a seção anterior
menu-lift = Subir um nível
menu-remove-section = Remover a seção
add-here = Adicionar aqui
menu-new-scene = Nova cena
menu-new-section = Nova seção
menu-new-top-level-section = Nova seção de primeiro nível
menu-bring-back = Trazer de volta uma cena…
scene-title = Título da cena
menu-button-title = { $menu } ({ $keys })
keys-tab = Tab
keys-shift-tab = Shift+Tab
keys-shift-f10 = Shift+F10
cancel = Cancelar
wizard-step = Passo { $step } de { $count } · { $named }
wizard-next = Próximo
wizard-back = Voltar
asked-keep-writing = Continuar escrevendo
answer-delete = Excluir
answer-remove = Remover
answer-show-it = Mostrar
answer-discard = Descartar
answer-put-at-end = Colocar no fim da obra
answer-take-out = Tirar da obra
answer-move-to-trash = Mover para a lixeira
removed-meanwhile = Removida nesse meio-tempo
removed-meanwhile-told-unnamed = Outra pessoa removeu “{ $section }”. Sua cena agora está entre as cenas que não estão na obra.
removed-meanwhile-told = Outra pessoa removeu “{ $section }”. Sua cena “{ $scene }” agora está entre as cenas que não estão na obra.
place-gone = O lugar dela sumiu
place-gone-scene = Outra pessoa removeu o lugar para onde ia sua nova cena. Ela começa com “{ $begins }”.
place-gone-section = Outra pessoa removeu o item depois do qual sua nova seção “{ $section }” ia ficar.
renamed-meanwhile-heading-told = Enquanto você editava este título, outra pessoa o renomeou para “{ $theirs }”. O seu é “{ $mine }”.
asked-remove-section = Remover esta seção?
asked-remove-section-told = As cenas dela saem da obra, mas não são excluídas. Você vai encontrá-las entre as cenas que não estão na obra. As seções dentro dela sobem um nível.
asked-remove-chosen = Remover o que foi escolhido?
chosen-scenes =
    { $scenes ->
        [one] { $scenes } cena escolhida.
       *[other] { $scenes } cenas escolhidas.
    }
chosen-sections =
    { $sections ->
        [one] { $sections } seção escolhida.
       *[other] { $sections } seções escolhidas.
    }
chosen-both =
    { $scenes ->
        [one] { $scenes } cena
       *[other] { $scenes } cenas
    } e { $sections ->
        [one] { $sections } seção
       *[other] { $sections } seções
    } escolhidas.
chosen-whole = Cada seção é removida junto com as seções dentro dela e todas as suas cenas.
chosen-ways-work = Se você tirá-las da obra, as cenas vão para as cenas que não estão na obra. Se você movê-las para a lixeira, pode restaurá-las lá por 30 dias.
chosen-ways-loose = Se você movê-las para a lixeira, pode restaurá-las lá por 30 dias.
placing = Levar para a obra
placing-told-unnamed = A cena vai para o fim da seção que você escolher.
placing-told = “{ $scene }” vai para o fim da seção que você escolher.
placing-sections = Seções da obra
bring-back = Trazer de volta uma cena
looking = Procurando…
bring-back-none = Todas as cenas já estão na obra.
bring-back-told = Estas cenas não estão na obra. A que você escolher entra onde você clicou.
bring-back-find = Procurar uma cena
bring-back-no-match = Nenhuma cena corresponde.

contents-unfold-all = Expandir tudo
contents-fold-all = Recolher tudo
contents-not-done = { $count ->
        [one] { $count } comentário pendente
       *[other] { $count } comentários pendentes
    }
contents-unfold = Expandir { $section }
reading-reading = Lendo
reading-live = A obra como está agora
reading-live-mark = Ao vivo
reading-what-to-read = O que ler
reading-copies = Cópias de leitura · { $count }
reading-no-copies = Ainda não há cópias de leitura.
reading-copy = Cópia de leitura
copy-by-you = Você
copy-by-a-former-member = Um ex-membro
comments = Comentários
comments-nothing-yet = Nada foi dito sobre esta cópia ainda.
comments-nobody-reads = Ninguém lê esta cópia ainda
comments-nobody-reads-comment-first = Antes de compartilhar você pode deixar comentários para seus leitores. Explique uma escolha ou peça um retorno detalhado. Selecione um trecho, escolha Comentar e depois Os leitores.
comments-your-drafts = Seus rascunhos · { $count }
comments-your-drafts-named = Seus rascunhos
comments-drafts-only-you = só você os vê
comments-delete = Apagar
comments-delete-draft = Apagar este rascunho
comments-on-section = Sobre “{ $section }”
comments-on-scene = Sobre uma cena de “{ $section }”
comments-on-whole = Sobre a cópia inteira
comments-quote = “{ $quote }”
comments-show-in-the-text = Mostrar no texto
comments-comment-on-whole = Comentar a cópia inteira
comments-comment-on-section = Comentar “{ $section }”
comments-comment-on-this-scene = Comentar esta cena
comments-comment-on-passage = Comentar
comments-new-draft = Um rascunho novo
comments-comment = Comentar
comments-new-comment = Um comentário novo
comments-not-kept = Seu comentário não foi salvo. Tente de novo.
comments-seen-by = Quem vê
comments-seen-by-anyone = Qualquer pessoa
comments-seen-by-members = Os membros
comments-seen-by-readers = Os leitores
comments-seen-by-you-and-the-authors = Você e os autores
comments-seen-by-only-me = Só eu
comments-seen-by-readers-hint = Depois de enviado, todos os leitores desta cópia o veem, convidados também. Eles podem respondê-lo.
comments-seen-by-only-me-hint = Só você o vê, mesmo depois de enviado.
comments-seen-by-held = Outra pessoa respondeu, então quem vê não muda mais.
comments-your-comment = Seu comentário
comments-your-comment-placeholder = O que você achou?
comments-save-draft = Salvar o rascunho
comments-change = Alterar
comments-change-draft = Alterar este rascunho
comments-submit = { $count ->
        [one] Enviar 1 comentário
       *[other] Enviar { $count } comentários
    }
comments-submit-hint = Depois de enviados, todos no projeto os veem.
comments-submit-hint-readers = Depois de enviados, os membros os veem. Todos os leitores desta cópia veem os que são para os leitores, convidados também.
comments-reply-read-by-the-guest = { $guest } é convidado e também lê sua resposta.
comments-reply-reaches-guests-named = Os convidados desta cópia só veem sua resposta se você os mencionar com @.
comments-reply-seen-by-authors = Só você e os autores veem sua resposta.
comments-submit-asked = Enviar seus comentários?
comments-submit-fate = { $count ->
        [one] Depois de enviado, todos no projeto veem seu comentário. Você ainda pode alterá-lo ou apagá-lo depois.
       *[other] Depois de enviados, todos no projeto veem seus { $count } comentários. Você ainda pode alterá-los ou apagá-los depois.
    }
comments-submit-fate-readers = { $count ->
        [one] Todos os leitores desta cópia veem seu comentário para os leitores, convidados também.
       *[other] Todos os leitores desta cópia veem seus { $count } comentários para os leitores, convidados também.
    }
comments-submit-fate-only-me = { $count ->
        [one] Só você vê seu comentário marcado “Só eu”, mesmo depois de enviado.
       *[other] Só você vê seus { $count } comentários marcados “Só eu”, mesmo depois de enviados.
    }
comments-submit-cancel = Ainda não
comments-given = Comentários · { $count }
comments-given-named = Comentários enviados
comments-showing = Mostrar
comments-not-done = Pendentes · { $count }
comments-done = Feitos · { $count }
comments-by-reader = Por leitor
comments-none-not-done = Nada mais pendente.
comments-none-done = Nada marcado como feito ainda.
comments-you = Você
comments-by-a-former-member = Um ex-membro
comments-erased = Comentário apagado
comments-erased-writer = Apagado
comments-guest = Convidado
comments-giver-guest = { $name } (convidado)
comments-edited = editado
comments-mark-done = Feito
comments-marked-done = Feito
comments-none-on-scene = Ainda não há comentários sobre esta cena.
comments-on-the-scene = Sobre a cena inteira
comments-none-on-section = Ainda não há comentários sobre esta seção.
comments-on-the-section = Sobre a seção inteira
comments-flag = { $count ->
        [one] { $count } comentário pendente sobre esta cena
       *[other] { $count } comentários pendentes sobre esta cena
    }
comments-flag-section = { $count ->
        [one] { $count } comentário pendente sobre esta seção
       *[other] { $count } comentários pendentes sobre esta seção
    }
comments-marks = Comentários no texto
comments-marks-hide = Ocultar os comentários no texto
comments-marks-show = Mostrar os comentários no texto
comments-open-in-copy = Abrir na cópia
comments-show-done = Mostrar feitos · { $count }
comments-filter-pending = Pendentes
comments-filter-done = Feitos
comments-filter-all = Todos
comments-newest-first = Mais recentes primeiro
comments-oldest-first = Mais antigos primeiro
comments-about = Sobre
comments-about-anything = Tudo
comments-about-copies = Cópias de leitura
comments-by = Por
comments-by-everyone = Todos
comments-in-copy = em “{ $copy }”
comments-kind-text = Texto
comments-whole-work = A obra inteira
comments-none-yet = Ainda não há comentários. Peça comentários aos seus leitores de teste sobre uma cópia de leitura.
comments-to-reading = Para a vista de leitura
comments-show-more = Mostrar mais
comments-pending-tab = { $count ->
        [one] { $count } comentário pendente
       *[other] { $count } comentários pendentes
    }
comments-given-since = { $count ->
        [one] Um comentário novo · Mostrar
       *[other] { $count } comentários novos · Mostrar
    }
comments-hide-done = Ocultar feitos
comments-mark-done-title = Marcar como feito
mark-card = Comentários sobre estas palavras
mark-card-replies = { $count ->
        [one] { $count } resposta
       *[other] { $count } respostas
    }
mark-card-done = feito
mark-card-more = { $count ->
        [one] mais 1 sobre estas palavras
       *[other] mais { $count } sobre estas palavras
    }
mark-card-open = Abrir na coluna
mark-card-in-copy = Em “{ $copy }”
mark-card-inspector = Mostrar no inspetor
comments-mark-not-done-title = Marcar como pendente
comments-change-comment = Alterar este comentário
comments-delete-comment = Apagar este comentário
comments-delete-yours-asked = Apagar para sempre seu comentário?
comments-piece = Comentário
comments-all = Todos os comentários
comments-piece-not-there = Este comentário não existe, ou não existe mais.
comments-on-its-page = Este comentário em uma página própria, para criar um link
comments-open-page = Abrir em uma página própria
comments-copy-link = Copiar link
comments-mention-someone = Mencionar alguém
comments-replies-named = Respostas
comments-replies = { $count ->
        [one] { $count } resposta
       *[other] { $count } respostas
    }
comments-hide-replies = Ocultar respostas
comments-reply = Responder
comments-reply-to-comment = Responder a este comentário
comments-reply-to-reply = Responder a esta resposta
comments-send-reply = Enviar resposta
comments-save-reply = Salvar a resposta
comments-change-reply = Alterar esta resposta
comments-delete-reply = Apagar esta resposta
comments-delete-reply-asked = Apagar para sempre sua resposta?
comments-delete-theirs-asked = Apagar para sempre este comentário de { $who }?
comments-delete-erased-asked = Remover este comentário apagado para sempre?
comments-delete-theirs-fate = Ele some para todos e não pode ser recuperado.
comments-delete-keep = Manter
comments-delete-for-good = Apagar para sempre
comment-on-live = Seu comentário vai para uma cópia de leitura
comment-on-live-why = A obra continua mudando, então os comentários ficam numa cópia de leitura: a obra inteira, congelada como está agora. Todos no projeto a encontram entre as cópias, e você passa para ela. Seu comentário começa como um rascunho que só você vê; envie-o, com outros, quando estiver pronto.
comment-on-live-name = Nome da cópia
comment-on-live-open = Aberta a comentários
comment-on-live-open-until = 30 dias, até { $day }
comment-on-live-deleted = Apagada com seus comentários
comment-on-live-deleted-on = depois de 90 dias, em { $day }
comment-on-live-later = Você pode renomear a cópia e estender as duas datas depois.
comment-on-live-make = Fazer a cópia e manter o rascunho
comment-on-live-passage-changed = A cena mudou antes de a cópia ser feita, então seu rascunho é sobre a cena inteira. Selecione o trecho de novo para comentá-lo.
copy-extent-work = a obra toda
copy-extent-sections = { $count ->
        [one] uma seção
       *[other] { $count } seções
    }
copy-extent-scenes = { $count ->
        [one] uma cena
       *[other] { $count } cenas
    }
copy-open-until = Aberta até { $day }
copy-open-no-end = Aberta, sem fim
copy-closed-since = Fechada em { $day }
copy-deleted-on = Excluída em { $day }
copy-kept = Guardada para sempre
copy-not-done = { $count ->
        [one] { $count } pendente
       *[other] { $count } pendentes
    }
copy-your-drafts = { $count ->
        [one] { $count } rascunho seu
       *[other] { $count } rascunhos seus
    }
copy-line-frozen = Congelada em { $day }
copy-line-open-until = aberta até { $day }
copy-line-open-no-end = aberta sem fim
copy-line-closed = fechada desde { $day }
copy-line-deleted = excluída em { $day }
copy-line-kept = guardada para sempre
copy-tools = Mais sobre esta cópia
reading-set-up = Como o texto se lê
reading-text-size = Tamanho do texto
reading-text-size-small = Pequeno
reading-text-size-medium = Médio
reading-text-size-large = Grande
reading-text-size-larger = Maior
reading-font = Fonte
reading-font-sans = Sem serifa
reading-font-serif = Com serifa
reading-line-width = Largura da linha
reading-line-width-narrow = Estreita
reading-line-width-medium = Média
reading-line-width-wide = Larga
reading-line-spacing = Espaçamento
reading-line-spacing-tight = Justo
reading-line-spacing-normal = Normal
reading-line-spacing-loose = Amplo
reading-set-up-reset = Voltar ao padrão
reading-back = De volta onde você parou.
reading-back-in = De volta onde você parou, em “{ $section }”.
reading-from-the-beginning = Começar do início
copy-read-percent = { $percent }% lido
copy-read-to-the-end = Lido até o fim
copy-mark-read = Marcar como lido
copy-mark-not-read = Marcar como não lido
copy-rename = Renomear…
copy-delete = Excluir…
copy-rename-title = Renomear a cópia
copy-rename-confirm = Renomear
copy-extend = Estender datas…
copy-extend-title = Estender as datas
copy-extend-confirm = Estender
extend-as-is = Como está
extend-7 = Mais 7 dias
extend-30 = Mais 30 dias
extend-90 = Mais 90 dias
extend-365 = Mais um ano
copy-delete-title = Excluir a cópia?
copy-delete-told = “{ $name }” é excluída de vez, com todos os seus comentários. Isso não pode ser desfeito.
copy-delete-confirm = Excluir de vez
share-copy = Compartilhar uma cópia de leitura
share-copy-intro = A cópia mostra a obra como está agora. O que você mudar depois não entra nela.
share-what = O que compartilhar
share-whole = A obra toda
share-sections = Seções em sequência
share-sections-chosen = { $count ->
        [one] Uma seção escolhida. Marcar uma mais distante inclui as do meio.
       *[other] { $count } seções escolhidas. Marcar uma mais distante inclui as do meio.
    }
share-sections-none = Marque as seções que quer compartilhar.
share-scenes = Cenas em sequência
share-scenes-chosen = { $count ->
        [one] Uma cena escolhida. Marcar uma mais distante inclui as do meio.
       *[other] { $count } cenas escolhidas. Marcar uma mais distante inclui as do meio.
    }
share-scenes-none = Marque as cenas que quer compartilhar.
share-name = Nome da cópia
share-name-default = Cópia de leitura, { $day }
share-open = Aberta a comentários
share-open-7 = 7 dias
share-open-30 = 30 dias
share-open-90 = 3 meses
share-open-no-end = Sem fim
share-open-until = Até…
share-open-on = Aberta até
share-open-hint = Até { $day }. Seus leitores podem lê-la e comentá-la até lá.
share-open-hint-no-end = Sem fim. Seus leitores podem lê-la e comentá-la enquanto ela for guardada.
share-kept = Excluída com seus comentários
share-kept-90 = Após 90 dias
share-kept-365 = Após um ano
share-kept-ever = Guardar para sempre
share-kept-until = Em…
share-kept-on = Excluída em
share-kept-hint = Em { $day }. Os membros podem lê-la, com seus comentários, até lá.
share-kept-hint-ever = Guardada para sempre, com seus comentários.
share-cancel = Cancelar
share-make = Fazer a cópia
share-step-what = O que você compartilha
share-step-how-long = Por quanto tempo
share-step-who = Quem a lê
share-whole-hint = Tudo o que há na obra, como está agora
share-sections-hint = De uma seção até outra
share-scenes-hint = De uma cena até outra
share-summary-sections = { $count ->
        [one] { $count } seção
       *[other] { $count } seções
    }
share-summary-scenes = { $count ->
        [one] { $count } cena
       *[other] { $count } cenas
    }
share-summary = O que você escolheu
share-row-what = Compartilhado
share-row-open = Aberta até
share-row-open-no-end = sem fim
share-row-kept = Excluída em
share-row-kept-ever = nunca, guardada para sempre
share-row-change = Alterar
share-known-accounts = Convidados conhecidos com conta
share-no-mail-addresses = Esta instância não envia e-mails, então não é possível convidar endereços. Escolha um convidado conhecido pelo nome.
share-make-and-invite = Fazer a cópia e convidar { $count }
share-make-and-invite-nobody-yet = Fazer a cópia e convidar
share-then = O que acontece depois de criada
share-now = Compartilhar já com leitores
share-now-hint = Cada pessoa que você nomear recebe um link próprio. Ele chega por e-mail ou por um aviso se ela tiver conta.
share-now-hint-no-mail = Esta instância não envia e-mails. Você só pode escolher convidados conhecidos com conta. Eles recebem um aviso.
share-now-unreachable = Esta instância não envia e-mails e nenhum convidado conhecido tem conta. Ninguém pode ser convidado ainda.
share-only-make = Só criar, quero comentar antes
share-only-make-hint = Ninguém é convidado ainda. Compartilhe a cópia pelo menu dela quando seus comentários estiverem prontos.
share-made-invited = { $count ->
        [one] A cópia está feita e 1 pessoa foi convidada.
       *[other] A cópia está feita e { $count } pessoas foram convidadas.
    }
share-made-not-invited = A cópia está feita, mas os convites não saíram. Convide-as pelo menu da cópia.
this-section = Esta seção
inspector-nothing-yet = Coloque o cursor numa cena ou num título para vê-lo aqui.
inspector-section-removed = Esta seção foi removida.
pinned-ideas = Ideias anotadas
pinned-none = Nenhuma ideia anotada aqui.
pin-an-idea = Anotar uma ideia
section-unpin = Tirar { $idea }
drawn-from = Inspira-se em
drawn-from-none = Nenhuma ideia vinculada ainda.
link-an-idea = Vincular uma ideia
unlink-idea = Desvincular { $idea }
pin-ideas = Anotar ideias
ideas-to-pin = Ideias para anotar
every-idea-pinned = Todas as ideias deste projeto já estão anotadas na estrutura.
pin-ideas-confirm =
    { $count ->
        [0] Anotar
        [1] Anotar
       *[other] Anotar { $count }
    }
link-ideas = Vincular ideias
ideas-to-link = Ideias para vincular
every-idea-linked = Todas as ideias deste projeto já estão vinculadas.
link-ideas-confirm =
    { $count ->
        [0] Vincular
        [1] Vincular
       *[other] Vincular { $count }
    }
find-an-idea = Procurar uma ideia
no-idea-matches = Nenhuma ideia corresponde.

refusals = Alterações que não puderam ser aplicadas
refusals-told = Estas alterações foram salvas, mas nem todas as partes do Weaveling as receberam. Corrija a causa e tente de novo, ou confirme-as para silenciar o alarme. Você pode remover uma alteração cuja lista foi reconstruída depois. A lista já a contém.
refusals-none = Não há mais nada para ver.
refusals-list = Alterações recusadas
close = Fechar
dialog-close = Fechar a caixa de diálogo
refusal-wordless = Uma alteração não chegou a todas as partes do Weaveling.
refusal-given-up = Abandonada em { $when }
refusal-details = Detalhes
refusal-listener = Receptor
refusal-message = Mensagem
refusal-attempts = Tentativas
refusal-reason = Motivo
refusal-retry = Tentar de novo
refusal-too-old = Esta alteração tem mais de 30 dias e não é tentada de novo, porque aquilo de que tratava pode não existir mais. Confirme-a para silenciar o alarme.
refusal-acknowledge = Confirmar
alarm-note = Algumas alterações não puderam ser aplicadas.
alarm-show = Mostrar
rebuilds = Reconstruções
rebuilds-told = As listas são mantidas a partir do que aconteceu. Quando uma lista muda de forma, ela é reconstruída do começo. Enquanto isso, ela continua utilizável.
rebuilds-none = Nenhuma lista é conhecida ainda.
rebuilds-running = { $count ->
    [one] Reconstruindo { $count } lista
   *[other] Reconstruindo { $count } listas
}
rebuilds-all-up-to-date = { $count ->
    [one] A única lista está em dia. Nada está sendo reconstruído.
   *[other] As { $count } listas estão em dia. Nada está sendo reconstruído.
}
rebuilds-more-up-to-date = { $count ->
    [one] Mais { $count } lista está em dia
   *[other] Mais { $count } listas estão em dia
}
rebuilds-show-them = Mostrar
rebuilds-hide-them = Ocultar
rebuild = Reconstruir
rebuild-shape = Forma { $shape }
rebuild-shape-changing = Forma { $kept } → { $wanted }
rebuild-running = Em andamento
rebuild-stuck = Travada. Nada avançou em 10 minutos.
rebuild-waiting = Esperando { $owner } enviar tudo de novo
rebuild-failures = { $count ->
    [one] Concluída com { $count } falha
   *[other] Concluída com { $count } falhas
}
rebuild-up-to-date = Em dia
rebuild-started-automatically = iniciada sozinha em { $when }, porque esta versão tem a forma { $shape }
rebuild-started-by-you = iniciada por você em { $when }
rebuild-started-by-operator = iniciada em { $when } por uma pessoa que administra
rebuild-progress = { $done } de cerca de { $about }
rebuild-left = { $minutes ->
    [one] Falta cerca de um minuto
   *[other] Faltam cerca de { $minutes } minutos
}
rebuild-failed = { $count ->
    [one] { $count } entrada não pôde ser reconstruída
   *[other] { $count } entradas não puderam ser reconstruídas
}
rebuilds-feature-projects = Projetos
rebuilds-feature-scenes = Cenas
rebuilds-feature-ideas = Ideias
rebuilds-feature-boards = Quadros
rebuilds-feature-outline = Estruturas
rebuilds-feature-readings = Cópias de leitura
rebuilds-feature-comments = Comentários
rebuilds-feature-guests = Convidados
rebuilds-feature-invitations = Convites
rebuilds-feature-assets = Mídias
rebuilds-feature-blocks = Bloqueios
rebuilds-feature-notifications = Notificações
rebuilds-feature-members = Membros
rebuilds-feature-accounts = Contas
rebuild-of-project-catalog = A lista de projetos
rebuild-of-project-restatement = Todos os projetos, enviados de novo quando pedidos
rebuild-of-scene-catalog = A lista de cenas
rebuild-of-idea-catalog = A lista de ideias
rebuild-of-board-catalog = A lista de quadros
rebuild-of-outline-catalog = A lista de estruturas
rebuild-of-reading-copy-catalog = A lista de cópias de leitura
rebuild-of-comments-catalog = A lista de comentários
rebuild-of-watch-catalog = A lista de quem acompanha o quê
rebuild-of-guest-invitation-catalog = A lista de convites para convidados
rebuild-of-guest-catalog = A lista de convidados que entraram
rebuild-of-known-project-guest-catalog = Os convidados que cada projeto conhece
rebuild-of-guest-project-names = Os nomes de projetos guardados para convidados
rebuild-of-invitation-catalog = A lista de convites
rebuild-of-invitation-project-names = Os nomes de projetos guardados para convites
rebuild-of-asset-project-names = Os nomes de projetos guardados para mídias
rebuild-of-block-project-names = Os nomes de projetos guardados para bloqueios
rebuild-of-notice-catalog = A lista de avisos
rebuild-of-notification-project-names = Os nomes de projetos guardados para notificações
rebuild-of-member-catalog = A lista de quem pode trabalhar em qual projeto
rebuild-of-member-project-trash = Os projetos na lixeira guardados para membros
rebuild-of-account-catalog = A lista de contas
rebuild-of-account-project-trash = Os projetos na lixeira guardados para contas
rebuild-waiting-for-projects = Esperando todos os projetos serem enviados de novo
rebuild-started = iniciada em { $when }
toast-later = Depois
toast-undo = Desfazer
toast-open-trash = Abrir a lixeira
toast-redo = Refazer
undone-in-scene = Desfeito: uma alteração em “{ $scene }”.
undone-in-scene-unnamed = Desfeito: uma alteração em uma cena.
redone-in-scene = Refeito: uma alteração em “{ $scene }”.
redone-in-scene-unnamed = Refeito: uma alteração em uma cena.
undo-scene-gone = Essa alteração estava em uma cena que não existe mais. Por isso não foi desfeita.
redo-scene-gone = Essa alteração estava em uma cena que não existe mais. Por isso não foi refeita.
undone-moved = { $shape ->
    [named] Desfeito: “{ $scene }” movida.
    [unnamed] Desfeito: uma cena movida.
   *[several] Desfeito: { $count } cenas movidas.
}
redone-moved = { $shape ->
    [named] Refeito: “{ $scene }” movida.
    [unnamed] Refeito: uma cena movida.
   *[several] Refeito: { $count } cenas movidas.
}
undo-moved-since = { $shape ->
    [named] “{ $scene }” foi movida nesse meio-tempo. Por isso esse passo não foi desfeito.
    [unnamed] A cena foi movida nesse meio-tempo. Por isso esse passo não foi desfeito.
   *[several] As cenas foram movidas nesse meio-tempo. Por isso esse passo não foi desfeito.
}
redo-moved-since = { $shape ->
    [named] “{ $scene }” foi movida nesse meio-tempo. Por isso esse passo não foi refeito.
    [unnamed] A cena foi movida nesse meio-tempo. Por isso esse passo não foi refeito.
   *[several] As cenas foram movidas nesse meio-tempo. Por isso esse passo não foi refeito.
}
undone-section = { $kind ->
    [added] Desfeito: “{ $section }” adicionada.
    [nested] Desfeito: “{ $section }” aninhada.
    [lifted] Desfeito: “{ $section }” subiu um nível.
   *[renamed] Desfeito: renomeada de volta para “{ $section }”.
}
redone-section = { $kind ->
    [added] Refeito: “{ $section }” adicionada.
    [nested] Refeito: “{ $section }” aninhada.
    [lifted] Refeito: “{ $section }” subiu um nível.
   *[renamed] Refeito: renomeada para “{ $section }”.
}
undo-section-since = { $kind ->
    [filled] Algo foi colocado em “{ $section }” nesse meio-tempo. Por isso esse passo não foi desfeito.
    [renamed] “{ $section }” foi renomeada nesse meio-tempo. Por isso esse passo não foi desfeito.
   *[moved] “{ $section }” foi movida nesse meio-tempo. Por isso esse passo não foi desfeito.
}
redo-section-since = { $kind ->
    [renamed] “{ $section }” foi renomeada nesse meio-tempo. Por isso esse passo não foi refeito.
   *[moved] “{ $section }” foi movida nesse meio-tempo. Por isso esse passo não foi refeito.
}
undo-section-gone = Essa alteração estava em uma seção que não existe mais. Por isso não foi desfeita.
redo-section-gone = Essa alteração estava em uma seção que não existe mais. Por isso não foi refeita.
redo-added-since = O lugar dessa seção não existe mais. Por isso esse passo não foi refeito.
undone-removed = { $shape ->
    [named] Desfeito: “{ $section }” removida.
    [sections] Desfeito: { $count } seções removidas.
   *[chosen] Desfeito: o que foi escolhido removido.
}
redone-removed = { $shape ->
    [named] Refeito: “{ $section }” removida.
    [sections] Refeito: { $count } seções removidas.
   *[chosen] Refeito: o que foi escolhido removido.
}
undo-removed-since = Algo ali mudou nesse meio-tempo. Por isso esse passo não foi desfeito.
redo-removed-since = Algo ali mudou nesse meio-tempo. Por isso esse passo não foi refeito.
undone-trashed = { $shape ->
    [named] Desfeito: “{ $scene }” excluída.
    [unnamed] Desfeito: uma cena excluída.
   *[several] Desfeito: { $count } cenas excluídas.
}
redone-trashed = { $shape ->
    [named] Refeito: “{ $scene }” excluída.
    [unnamed] Refeito: uma cena excluída.
   *[several] Refeito: { $count } cenas excluídas.
}
undo-trashed-since = { $shape ->
    [named] “{ $scene }” não está mais na lixeira. Por isso esse passo não foi desfeito.
    [unnamed] A cena não está mais na lixeira. Por isso esse passo não foi desfeito.
   *[several] As cenas não estão mais na lixeira. Por isso esse passo não foi desfeito.
}
redo-trashed-since = { $shape ->
    [named] “{ $scene }” foi excluída nesse meio-tempo. Por isso esse passo não foi refeito.
    [unnamed] A cena foi excluída nesse meio-tempo. Por isso esse passo não foi refeito.
   *[several] As cenas foram excluídas nesse meio-tempo. Por isso esse passo não foi refeito.
}
scene-trashed = “{ $scene }” está na lixeira. Você pode restaurá-la lá por 30 dias.
scene-trashed-unnamed = A cena está na lixeira. Você pode restaurá-la lá por 30 dias.
scene-being-written = { $who } está escrevendo nesta cena agora. Você pode excluí-la depois.
scene-being-written-unnamed = Outra pessoa está escrevendo nesta cena agora. Você pode excluí-la depois.
idea-delete = Excluir a ideia
comments-trashed = O comentário está na lixeira. Você pode restaurá-lo lá por 30 dias.
comments-reply-trashed = A resposta está na lixeira. Você pode restaurá-la lá por 30 dias.
comments-restore-refused = Não foi possível trazer o comentário de volta. Restaure-o pela lixeira.
idea-trashed = “{ $idea }” está na lixeira. Você pode restaurá-la lá por 30 dias.
idea-trashed-unnamed = A ideia está na lixeira. Você pode restaurá-la lá por 30 dias.
scenes-trashed = { $count ->
        [one] 1 cena está na lixeira. Você pode restaurá-la lá por 30 dias.
       *[other] { $count } cenas estão na lixeira. Você pode restaurá-las lá por 30 dias.
    }
updated-note = O Weaveling foi atualizado.
updated-reload = Recarregar
updated-view-hint = Esta aba ainda usa a versão anterior. Recarregue a página para abrir esta tela.
refusals-refused-by = Recusadas por
refusals-every-listener = Todos os receptores · { $count }
refusals-shown = O que mostrar
refusals-not-acknowledged = Não confirmadas
refusals-all = Todas
refusals-matching = { $count } recusadas no total.
refusals-matching-by = { $count } recusadas por { $listener }.
refusals-too-old = { $count ->
        [one] Uma delas é antiga demais para tentar de novo.
       *[other] { $count } delas são antigas demais para tentar de novo.
    }
refusals-try-all = Tentar todas as { $count } de novo
refusals-showing = Mostrando { $shown } de { $count }
refusals-more = Mostrar mais 20
refusals-settled = { $count ->
    [one] { $count } não é mais necessária.
   *[other] { $count } não são mais necessárias.
}
refusals-settled-why = A lista delas foi reconstruída depois que foram abandonadas. Ela já contém essas alterações. Por isso você pode removê-las com segurança.
refusals-let-go-all = Remover as { $count }
refusal-rebuilt-since = a lista foi reconstruída depois e já contém esta alteração
refusal-let-go = Remover
refusals-try-all-asked = { $count ->
        [one] Tentar uma alteração de novo?
       *[other] Tentar { $count } alterações de novo?
    }
refusals-try-all-by = Elas voltam para { $listener }, a mais antiga primeiro. As que ele recusar de novo voltam aqui após mais cinco tentativas.
refusals-try-all-each = Cada uma volta para o receptor que a recusou, a mais antiga primeiro. As recusadas de novo voltam aqui após mais cinco tentativas.
refusals-try-all-too-old = { $count ->
        [one] Uma é antiga demais para tentar de novo. Ela fica na lista até você confirmá-la.
       *[other] { $count } são antigas demais para tentar de novo. Elas ficam na lista até você confirmá-las.
    }
refusal-by-accept-taken-up-invitation = Alguém aceitou um convite, mas ele ainda aparece como aberto. Ninguém foi adicionado ao projeto do convite.
refusal-by-accounts-remember-trashed-projects = A parte de contas não soube que um projeto foi movido para a lixeira, restaurado ou excluído. Alguém pode aceitar um convite para o projeto enquanto ele está na lixeira. Ou um convite pode não funcionar depois que o projeto foi restaurado.
refusal-by-appearances-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de aparições. Onde as ideias do projeto aparecem pode ser mostrado às pessoas erradas.
refusal-by-appearances-remember-standing = A parte de aparições não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. Onde as ideias dele aparecem pode ser mostrado enquanto ele está na lixeira, ou não ser mostrado depois que foi restaurado.
refusal-by-assets-let-guests-see = Um convidado que entrou não chegou à parte de mídias. Ele não vê as imagens da cópia de leitura em que entrou.
refusal-by-assets-remember-operators = Uma mudança em quem opera esta instância do Weaveling não chegou à parte de mídias. Alguém que não é mais operador ainda pode definir limites de armazenamento. Ou um novo operador pode não conseguir defini-los.
refusal-by-keep-refusals = Uma alteração recusada não pôde ser guardada aqui. Ela é tentada de novo até ser guardada.
refusal-by-refusals-remember-operators = Uma mudança em quem opera esta instância do Weaveling não chegou à parte de alterações recusadas. Alguém que não é mais operador ainda pode vê-las. Ou um novo operador pode não vê-las.
refusal-by-refusals-remember-rebuilds = Uma reconstrução concluída de uma lista não chegou à parte de alterações recusadas. As alterações que a reconstrução tornou desnecessárias não aparecem como resolvidas. Por isso você não pode removê-las.
refusal-by-keep-list-rebuilds = Não foi possível guardar aqui como anda a reconstrução de uma lista. Reconstruções pode mostrar um estado antigo da lista até ela mudar de novo. Tente de novo.
refusal-by-rebuilds-remember-operators = Uma mudança em quem opera esta instância do Weaveling não chegou à parte de listas reconstruídas. Alguém que não é mais operador ainda pode vê-las. Ou um novo operador pode não vê-las.
refusal-by-assets-remember-people = O cadastro ou a exclusão de uma conta não chegou à parte de mídias. A visão do armazenamento pode não mostrar o nome e o endereço da conta, ou ainda mostrar uma conta excluída.
refusal-by-assets-remember-pictures = A nova foto de uma conta, ou a remoção dela, não chegou à parte de mídias. A imagem pode continuar protegida contra exclusão, ou não ser excluída embora isso tenha sido pedido.
refusal-by-assets-remember-project-names = O novo nome de um projeto ou a exclusão dele não chegou à parte de mídias. A visão do armazenamento pode mostrar um nome antigo, ou ainda mostrar um projeto excluído.
refusal-by-assets-remember-reading-copy-images = Quais imagens uma cópia de leitura mostra não chegou à parte de mídias. Uma imagem pode continuar protegida contra exclusão embora nenhuma cópia a mostre, ou não estar protegida embora uma cópia a mostre.
refusal-by-assets-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de mídias. As pessoas erradas podem ver ou enviar as imagens do projeto. O mesmo vale para ver as imagens próprias de uma conta.
refusal-by-assets-remember-scene-images = Quais imagens uma cena mostra não chegou à parte de mídias. Uma imagem pode continuar protegida contra exclusão embora nenhuma cena a mostre, ou não estar protegida embora uma cena a mostre.
refusal-by-assets-remember-standing = A parte de mídias não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. As imagens dele podem ser mostradas enquanto ele está na lixeira, ou não ser mostradas depois que foi restaurado.
refusal-by-assets-sweep-deleted-owner = As imagens de um projeto ou de uma conta excluídos não foram excluídas. Elas ainda ocupam armazenamento.
refusal-by-blocks-block-projects-for-addresses = Um endereço pediu a um projeto que não o convidasse de novo, e a parte de bloqueios não recebeu o pedido. O projeto pode convidar esse endereço de novo.
refusal-by-blocks-forget-deleted-accounts = A exclusão de uma conta não chegou à parte de bloqueios. Os bloqueios dela mantêm o ID dela, e o resumo do endereço dela continua conhecido.
refusal-by-blocks-remember-account-addresses = Uma conta foi criada, e a parte de bloqueios não soube o endereço dela. O que o endereço bloqueou continua sendo do endereço e ainda mantém os projetos afastados. Mas a conta não encontra isso em Bloqueados.
refusal-by-blocks-remember-projects = A criação, o novo nome ou a exclusão de um projeto não chegou à parte de bloqueios. O projeto pode ainda não poder ser bloqueado, mostrar um nome antigo entre os bloqueios ou continuar bloqueado depois de excluído.
refusal-by-boards-remember-deleted-projects = A parte de quadros não soube que um projeto foi excluído. Então um quadro ainda pode ser aberto para esse projeto.
refusal-by-boards-remember-projects-of-ideas = A parte de quadros não soube a qual projeto uma nova ideia pertence. Então um quadro de outro projeto pode fixar essa ideia.
refusal-by-boards-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de quadros. As pessoas erradas podem ver os quadros do projeto ou fixar ideias neles.
refusal-by-boards-remember-standing = A parte de quadros não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. Os quadros dele podem ser mostrados ou alterados enquanto ele está na lixeira, ou não depois que foi restaurado.
refusal-by-broadcast-board-changes = Uma mudança não foi enviada a quem está com ela aberta.
refusal-by-broadcast-idea-changes = Uma mudança numa ideia não foi enviada a quem está com o projeto dela aberto.
refusal-by-broadcast-membership-changes = Uma mudança não foi enviada a quem está com ela aberta.
refusal-by-broadcast-outline-changes = Uma mudança não foi enviada a quem está com ela aberta.
refusal-by-broadcast-project-changes = Uma mudança não foi enviada a quem está com ela aberta.
refusal-by-catalogue-account = Uma mudança numa conta não chegou à lista de contas.
refusal-by-catalogue-board = Um quadro não chegou à lista de quadros.
refusal-by-catalogue-comments = Um comentário foi escrito, alterado, excluído ou apagado, mas as listas de comentários não mostram isso.
refusal-by-catalogue-guest = Um convidado entrou, recebeu o próprio link de novo, foi renomeado, excluído ou deixado entrar de novo, mas a lista de quem entrou não mostra isso. Ele pode não conseguir entrar pelo próprio link, o link antigo pode ainda deixá-lo entrar, ele aparece com o nome anterior, ou como dentro ou excluído quando não está mais.
refusal-by-catalogue-guest-invitation = Um convite para convidados foi feito, usado ou retirado, mas a lista de convites de uma cópia não mostra isso.
refusal-by-catalogue-idea = Uma mudança numa ideia não chegou à lista de ideias.
refusal-by-catalogue-invitation = Uma mudança num convite não chegou à lista de convites dos operadores.
refusal-by-catalogue-known-project-guest = Alguém que um projeto conhece como convidado entrou, consentiu, foi contactado ou renomeado, saiu ou foi esquecido, mas a lista de convidados conhecidos do projeto não mostra isso. Ele pode aparecer com um nome antigo, na ordem errada, ou ser esquecido cedo ou tarde demais.
refusal-by-catalogue-members = Uma mudança nos membros de um projeto não chegou à lista de quem pode trabalhar em qual projeto.
refusal-by-catalogue-notice = Um aviso registrado, dispensado ou tentado por um meio não chegou à lista de avisos da conta.
refusal-by-catalogue-outline = Uma estrutura não chegou à lista de estruturas.
refusal-by-catalogue-project = Uma mudança num projeto não chegou à sua lista de projetos.
refusal-by-catalogue-reading-copy = Uma cópia de leitura não chegou à lista de cópias de um projeto. Ela pode faltar na lista, mostrar um nome ou datas antigas, ou continuar na lista depois de excluída.
refusal-by-catalogue-scene = O nome de uma cena na estrutura não foi atualizado.
refusal-by-start-project-rebuilds = Foi pedida a reconstrução das listas com dados de projetos, mas ela não começou. Tente de novo.
refusal-by-start-scene-rebuilds = Foi pedida a reconstrução de uma lista de cenas, mas ela não começou. Tente de novo.
refusal-by-start-idea-rebuilds = Uma reconstrução da lista de ideias foi pedida, mas não começou. Tente de novo.
refusal-by-start-board-rebuilds = Uma reconstrução da lista de quadros foi pedida, mas não começou. Tente de novo.
refusal-by-start-outline-rebuilds = Uma reconstrução da lista de estruturas foi pedida, mas não começou. Tente de novo.
refusal-by-start-reading-rebuilds = Uma reconstrução da lista de cópias de leitura foi pedida, mas não começou. Tente de novo.
refusal-by-start-comments-rebuilds = Uma reconstrução das listas de comentários e da lista de quem acompanha o quê foi pedida, mas não começou. Tente de novo.
refusal-by-start-guest-rebuilds = Foi pedida a reconstrução de uma lista da parte de convidados, mas ela não começou. Tente de novo.
refusal-by-finish-guest-rebuilds = Todos os projetos foram enviados de novo, mas os nomes de projetos da parte de convidados não foram marcados como reconstruídos. Tente de novo.
refusal-by-start-invitation-rebuilds = Foi pedida a reconstrução de uma lista da parte de convites, mas ela não começou. Tente de novo.
refusal-by-finish-invitation-rebuilds = Todos os projetos foram enviados de novo, mas os nomes de projetos da parte de convites não foram marcados como reconstruídos. Tente de novo.
refusal-by-start-asset-rebuilds = Foi pedida a reconstrução dos nomes de projetos da parte de mídias, mas ela não começou. Tente de novo.
refusal-by-finish-asset-rebuilds = Todos os projetos foram enviados de novo, mas os nomes de projetos da parte de mídias não foram marcados como reconstruídos. Tente de novo.
refusal-by-start-block-rebuilds = Foi pedida a reconstrução dos nomes de projetos da parte de bloqueios, mas ela não começou. Tente de novo.
refusal-by-finish-block-rebuilds = Todos os projetos foram enviados de novo, mas os nomes de projetos da parte de bloqueios não foram marcados como reconstruídos. Tente de novo.
refusal-by-start-notification-rebuilds = Foi pedida a reconstrução de uma lista da parte de notificações, mas ela não começou. Tente de novo.
refusal-by-finish-notification-rebuilds = Todos os projetos foram enviados de novo, mas os nomes de projetos da parte de notificações não foram marcados como reconstruídos. Tente de novo.
refusal-by-start-member-rebuilds = Foi pedida a reconstrução de uma lista da parte de membros, mas ela não começou. Tente de novo.
refusal-by-finish-member-rebuilds = Todos os projetos foram enviados de novo, mas os projetos na lixeira da parte de membros não foram marcados como reconstruídos. Tente de novo.
refusal-by-start-account-rebuilds = Foi pedida a reconstrução de uma lista da parte de contas, mas ela não começou. Tente de novo.
refusal-by-finish-account-rebuilds = Todos os projetos foram enviados de novo, mas os projetos na lixeira da parte de contas não foram marcados como reconstruídos. Tente de novo.
refusal-by-catalogue-watches = Alguém começou ou deixou de acompanhar algo, mas a lista de quem acompanha o quê não mostra isso.
refusal-by-decline-invitation = Um convite foi recusado, mas ainda aparece como aberto. Ou a pessoa convidada o recusou, ou ele não era mais necessário porque o endereço já tem uma conta.
refusal-by-delete-abandoned-project = Um projeto ficou sem membros, porque a conta do último membro foi excluída. Mas o projeto não foi excluído. Ele e seu conteúdo continuam armazenados, embora ninguém possa usá-los.
refusal-by-delete-reading-copies-of-deleted-project = As cópias de leitura de um projeto excluído não foram excluídas. Elas continuam armazenadas até o dia de exclusão de cada uma, ou para sempre.
refusal-by-delete-scenes-of-deleted-project = As cenas de um projeto excluído não foram removidas. Novas cenas ainda podem ser criadas nesse projeto.
refusal-by-detach-deleted-scene = Uma cena excluída não pôde ser tirada da estrutura.
refusal-by-detach-deleted-idea = Uma ideia excluída não pôde ser tirada da estrutura.
refusal-by-detach-everywhere = Uma ideia excluída ou uma cena excluída não pôde ser tirada da estrutura.
refusal-by-detach-gone-attachments = Uma ideia excluída ou uma cena excluída não pôde ser tirada da estrutura.
refusal-by-disband-members-of-deleted-project = Os membros de um projeto excluído não foram removidos dele. Os donos ainda podem convidar pessoas para ele.
refusal-by-discard-boards-of-deleted-project = O quadro de um projeto excluído não foi removido.
refusal-by-delete-ideas-of-deleted-project = As ideias de um projeto excluído não foram removidas.
refusal-by-discard-outlines-of-deleted-project = A estrutura de um projeto excluído não foi removida.
refusal-by-comments-drop-drafts-of-deleted-account = Os rascunhos de uma conta excluída não foram descartados. O texto deles continua armazenado, embora ninguém possa mais enviá-los ou encontrá-los.
refusal-by-comments-drop-drafts-of-guests-gone = A exclusão de um convidado se tornou definitiva, ou ele foi esquecido, mas a parte de comentários não soube disso. Os rascunhos que ele deixou na cópia em que entrou continuam guardados, embora ninguém nunca vá vê-los.
refusal-by-comments-erase-comments-of-deleted-account = Quem tinha uma conta excluída pediu que seus comentários fossem apagados, mas eles não foram. O que a pessoa enviou ainda mostra o que ela escreveu, sem o nome dela.
refusal-by-comments-erase-comments-of-guests-forgotten = Um convidado foi esquecido e pediu que seus comentários fossem apagados, mas a parte de comentários não soube disso. O que ele enviou ainda mostra o que escreveu, sem o nome dele.
refusal-by-comments-erase-orphaned = Um comentário sobre uma cópia ou um comentário excluídos não foi apagado. O texto dele continua armazenado, embora ninguém possa mais encontrá-lo.
refusal-by-comments-settle-left-by-writer-gone = Um comentário de alguém que saiu não foi resolvido como pediu. O texto ou o nome dessa pessoa pode continuar armazenado.
refusal-by-comments-let-guests-in = Um convidado que entrou não chegou à parte de comentários. Ele pode não conseguir comentar a cópia de leitura em que entrou.
refusal-by-comments-remember-account-names = O cadastro ou a exclusão de uma conta não chegou à parte de comentários. Os comentários dela podem não mostrar quem os deu, ou ainda mostrar uma conta excluída.
refusal-by-comments-keep-outlines = A estrutura de uma obra não chegou à parte de comentários. A vista de comentários pode limitar uma seção ao que ela tinha antes.
refusal-by-comments-remember-guest-names = Um convidado que entrou, foi renomeado ou foi esquecido não chegou à parte de comentários. Os comentários dele aparecem sem nome, com o nome anterior, ou ainda com o nome de um convidado esquecido.
refusal-by-comments-remember-known-project-guests = Alguém que um projeto conhece como convidado entrou, consentiu, saiu ou foi esquecido, mas a parte de comentários não soube disso. Um convidado pode ser oferecido para menção embora tenha retirado o consentimento, ou não ser oferecido embora o tenha dado.
refusal-by-comments-remember-reading-copies = Uma cópia de leitura feita, prorrogada ou excluída não chegou à parte de comentários. Os comentários dela podem faltar entre os comentários do projeto, ainda ser aceitos depois que a cópia fechou, ou ser recusados enquanto ela está aberta.
refusal-by-comments-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de comentários. As pessoas erradas podem ver os comentários do projeto, marcá-los como feitos ou excluí-los.
refusal-by-comments-remember-standing = A parte de comentários não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. Os comentários dele podem ser mostrados enquanto ele está na lixeira, ou não ser mostrados depois que foi restaurado.
refusal-by-comments-stop-watching-deleted-threads = Um comentário foi excluído, mas ainda há quem acompanhe a conversa dele, embora nada mais seja avisado sobre ela.
refusal-by-comments-stop-watching-of-members-gone = Um membro saiu de um projeto ou foi removido, mas ainda acompanha as cópias de leitura dele.
refusal-by-comments-sweep-deleted-reading-copy = Os comentários de uma cópia de leitura excluída não foram excluídos. O texto deles continua armazenado, embora ninguém possa mais encontrá-los.
refusal-by-comments-watch-reading-copies-made = Uma cópia de leitura foi feita, mas quem a fez não a acompanha e não é avisado dos comentários sobre ela.
refusal-by-comments-watch-threads-written-in = Um comentário ou uma resposta foi enviado, mas quem o enviou não acompanha a conversa e não é avisado das respostas nela.
refusal-by-follow-assets-for-appearances = A parte de aparições não soube de uma mídia enviada ou excluída. Então onde ela aparece pode ser mostrado errado.
refusal-by-forget-appearances-of-deleted-project = Os lugares onde as ideias de um projeto excluído apareciam não foram removidos. Eles continuam armazenados.
refusal-by-forget-appearances-of-deleted-idea = Uma ideia excluída ainda aparece listada onde aparecia.
refusal-by-forget-blocks-of-the-gone = Os bloqueios de um projeto ou de uma conta excluídos não foram esquecidos. Eles continuam listados e mantêm o ID da conta.
refusal-by-forget-notices-of-deleted-account = Os avisos de uma conta excluída não foram excluídos. Eles e o nome da conta continuam armazenados até os avisos serem excluídos por serem antigos.
refusal-by-forget-notices-of-deleted-comments = Os avisos sobre um comentário excluído ou apagado não foram excluídos. Eles ficam no sino até serem dispensados ou excluídos por serem antigos.
refusal-by-forget-notices-of-ended-guest-invitation = Os avisos sobre um link usado, retirado ou excluído não foram excluídos. Eles ficam no sino até serem dispensados ou excluídos por serem antigos.
refusal-by-forget-notices-of-ended-invitation = Os avisos sobre um convite aceito, retirado, recusado ou encerrado não foram excluídos. Eles ficam até serem dispensados ou excluídos por serem antigos.
refusal-by-forget-notices-of-forgotten-guest = Um convidado pediu para ser esquecido, mas os avisos guardados para ele não foram excluídos. Eles são excluídos quando ficarem antigos.
refusal-by-found-members-of-started-project = Quem criou um projeto não virou dono dele. Essa pessoa pode não conseguir acessar o projeto.
refusal-by-guests-contact-known-project-guests = Um endereço foi convidado, mas o convidado conhecido do projeto com esse endereço não foi marcado como contactado. Ele pode ser esquecido cedo demais.
refusal-by-guests-remember-account-names = O cadastro ou a exclusão de uma conta não chegou à parte de convidados. Os links dela podem não dizer quem os compartilha, ou ainda mostrar uma conta excluída.
refusal-by-guests-remember-mail-blocks = Um bloqueio feito, suspenso ou esquecido não chegou à parte de convidados. Um endereço que bloqueia e-mails da instância pode receber por e-mail o próprio link de convidado ao entrar. Ou um que volta a permiti-los pode não receber.
refusal-by-guests-remember-project-names = O nome de um projeto ou a exclusão dele não chegou à parte de convidados. O que é compartilhado com uma conta pode não mostrar o nome da obra, ou mostrar um antigo.
refusal-by-guests-remember-reading-copies = Uma cópia de leitura feita, renomeada, prorrogada ou excluída não chegou à parte de convidados. Ela pode não ser compartilhável por links, ser compartilhada com um nome antigo ou depois de fechada. Ou os links de uma cópia excluída podem ficar para trás.
refusal-by-guests-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de convidados. As pessoas erradas podem ver ou alterar os links para as cópias de leitura do projeto.
refusal-by-guests-remember-standing = A parte de convidados não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. As cópias de leitura dele podem ser compartilhadas por links enquanto ele está na lixeira, ou não depois que foi restaurado.
refusal-by-guests-rename-known-project-guests = Um convidado foi renomeado, mas o nome com que o projeto o conhece não foi. Os donos e autores o encontram com o nome anterior entre quem podem convidar de novo.
refusal-by-guests-send-pending-invitations = Pessoas convidadas para uma cópia de leitura recém-feita não foram convidadas quando a parte de convidados soube dela. Elas não recebem link e são descartadas depois de uma hora.
refusal-by-guests-tell-mentioned-guests = Um comentário mencionou convidados, mas a parte de convidados não soube disso. Eles não recebem nenhum e-mail sobre isso.
refusal-by-guests-withdraw-links-of-members-gone = Um membro saiu de um projeto ou foi removido dele, mas a parte de convidados não soube disso. Os links que ele compartilhou para as cópias de leitura ainda deixam convidados entrar.
refusal-by-ideas-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de ideias. As pessoas erradas podem ver, anotar ou alterar as ideias do projeto.
refusal-by-ideas-remember-standing = A parte de ideias não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. As ideias dele podem ser mostradas ou alteradas enquanto ele está na lixeira, ou não depois que foi restaurado.
refusal-by-index-attachments = Uma mudança numa estrutura não foi registrada na lista do que cada estrutura contém.
refusal-by-index-outline-appearances = Onde uma ideia aparece na estrutura não foi atualizado.
refusal-by-index-pinned-ideas = Uma ideia foi fixada num quadro ou tirada dele, mas isso não foi registrado na lista de quais ideias cada quadro contém.
refusal-by-index-scene-appearances = Onde uma ideia ou uma mídia aparece nas suas cenas não foi atualizado.
refusal-by-invitations-forget-deleted-account = A parte de convites ainda guarda o nome e o endereço de uma conta excluída.
refusal-by-invitations-remember-blocks = Um bloqueio feito, suspenso ou esquecido não chegou à parte de convites. Uma conta pode ver um convite de um projeto que bloqueou, ou não ver um de um projeto que voltou a permitir.
refusal-by-invitations-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de convites. As pessoas erradas podem convidar outras para o projeto ou ver os convites dele.
refusal-by-invitations-remember-standing = A parte de convites não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. Pessoas podem convidar outras para ele enquanto ele está na lixeira, ou não conseguir depois que foi restaurado.
refusal-by-invitations-remember-who-signed-up = A parte de convites não soube de um novo cadastro. Convites enviados para o endereço dessa pessoa, ou enviados por ela, não mostram de quem são.
refusal-by-join-by-accepted-invitation = Alguém aceitou um convite para um projeto, mas não foi adicionado a ele. Essa pessoa não consegue acessar o projeto.
refusal-by-keep-invitation-tickets = Um convite novo ou alterado não chegou à parte de contas. O link dele pode não deixar o endereço convidado se cadastrar. Ou o link pode ainda funcionar depois que o convite foi retirado ou recusado.
refusal-by-keep-word-counts = A contagem de palavras de uma cena não foi atualizada.
refusal-by-let-go-of-deleted-account = Uma conta excluída não foi removida dos projetos dela. Ela ainda aparece como membro, talvez até como último dono de um projeto. O nome e o endereço dela continuam armazenados.
refusal-by-let-go-of-deleted-idea-everywhere = Uma ideia excluída não pôde ser tirada de um quadro.
refusal-by-let-go-of-gone-ideas = Uma ideia excluída não pôde ser tirada de um quadro.
refusal-by-list-the-trash = A lista da lixeira não soube que uma ideia, uma cena ou um comentário foi excluído, restaurado ou apagado para sempre. A lixeira de um projeto pode mostrar as coisas erradas.
refusal-by-mail-notice = Um aviso que chega por e-mail não foi enviado nem registrado como não enviado.
refusal-by-members-remember-trashed-projects = A parte de membros não soube que um projeto foi movido para a lixeira ou restaurado. Então as regras de quem pode ler e alterar o projeto podem estar erradas.
refusal-by-note-comments-given = Houve comentários numa cópia de leitura, mas quem a acompanha não recebeu notificação.
refusal-by-note-guest-mentioned = Um convidado foi mencionado num comentário, mas não recebeu e-mail sobre isso.
refusal-by-note-invited = Um convite foi feito, mas o endereço dele não recebeu notificação.
refusal-by-note-mentioned = Alguém foi mencionado num comentário, mas não recebeu notificação.
refusal-by-note-role-changed = O papel de alguém num projeto mudou, mas a pessoa não recebeu notificação.
refusal-by-note-shared-with-you = Algo foi compartilhado com uma conta pelo endereço dela, mas ela não recebeu notificação.
refusal-by-notifications-remember-blocks = Um bloqueio feito, suspenso ou esquecido não chegou à parte de notificações. Alguém pode ser convidado por um projeto que bloqueou, ou não saber de um que voltou a permitir.
refusal-by-notifications-remember-languages = A parte de notificações não soube qual idioma uma conta usa. Os e-mails dela podem sair em outro idioma.
refusal-by-notifications-remember-project-names = O novo nome de um projeto ou a exclusão dele não chegou à parte de notificações. Um aviso pode mostrar o nome errado do projeto, ou continuar listado depois que o projeto foi excluído.
refusal-by-notifications-remember-who-signed-up = A parte de notificações não soube de um novo cadastro. Um aviso não pode mostrar o nome dessa pessoa.
refusal-by-outline-remember-deleted-projects = A parte de estrutura não soube que um projeto foi excluído. Então uma estrutura ainda pode ser aberta para esse projeto.
refusal-by-outline-remember-projects-of-ideas = A parte de estrutura não soube a qual projeto uma nova ideia pertence. Então a estrutura de outro projeto pode incluí-la.
refusal-by-outline-remember-projects-of-scenes = A parte de estrutura não soube a qual projeto uma nova cena pertence. Então a estrutura de outro projeto pode incluí-la.
refusal-by-outline-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de estrutura. As pessoas erradas podem ler ou alterar a estrutura do projeto.
refusal-by-outline-remember-standing = A parte de estrutura não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. A estrutura dele pode ser mostrada enquanto ele está na lixeira, ou não ser mostrada depois que foi restaurado.
refusal-by-projects-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de projetos. As pessoas erradas podem ver, alterar, mover para a lixeira ou restaurar o projeto.
refusal-by-projects-remember-standing = A parte de projetos não atualizou quem pode fazer o quê num projeto depois que ele foi criado, movido para a lixeira, restaurado ou excluído. O projeto pode ser lido ou alterado enquanto está na lixeira, ou não depois que foi restaurado.
refusal-by-readings-keep-work-languages = Os detalhes de um projeto não chegaram à parte de leitura. A obra e as cópias feitas daqui em diante podem ficar marcadas com o idioma antigo da obra.
refusal-by-readings-keep-work-titles = O nome de um projeto ou a exclusão dele não chegou à parte de leitura. A obra pode mostrar o nome antigo do projeto, ou continuar lá depois que o projeto foi excluído.
refusal-by-readings-keep-outlines = A estrutura de uma obra não chegou à parte de leitura. A obra pode mostrar as seções como eram antes.
refusal-by-readings-keep-scene-texts = O texto de uma cena não chegou à parte de leitura. A obra pode mostrá-lo como era antes.
refusal-by-readings-let-guests-read = Um convidado que entrou não chegou à parte de leitura. Ele não consegue ler a cópia de leitura em que entrou.
refusal-by-readings-remember-account-names = O cadastro ou a exclusão de uma conta não chegou à parte de leitura. As cópias de leitura dela podem não mostrar quem as fez, ou ainda mostrar uma conta excluída.
refusal-by-readings-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de leitura. A obra do projeto pode ser mostrada às pessoas erradas.
refusal-by-readings-remember-standing = A parte de leitura não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. A obra dele pode ser mostrada enquanto ele está na lixeira, ou não ser mostrada depois que foi restaurado.
refusal-by-readings-forget-makers-of-deleted-accounts = A parte de leitura não soube que uma conta foi excluída. As cópias de leitura dela continuam a nomeá-la como autora.
refusal-by-readings-sweep-copies-of-deleted-project = A parte de leitura não soube que um projeto foi excluído. As cópias de leitura dele continuam armazenadas até o dia de exclusão de cada uma, ou para sempre.
refusal-by-remember-pictures = A parte de membros não soube que uma conta alterou ou removeu a foto. As listas de membros mostram a foto antiga, ou a inicial, dessa conta.
refusal-by-remember-project-members = Uma mudança nos membros de um projeto não chegou à parte de contas. Uma conta pode ser excluída enquanto ainda é a última dona de um projeto do qual outras pessoas fazem parte. Ou uma conta pode ser impedida de ser excluída embora não seja uma dona assim.
refusal-by-remember-project-names = O novo nome de um projeto ou a exclusão dele não chegou à parte de convites. Um convite para esse projeto pode mostrar o nome errado.
refusal-by-remember-project-of-idea = A parte de aparições não soube a qual projeto uma nova ideia pertence. Então os lugares onde essa ideia aparece não são mostrados.
refusal-by-remember-who-is-leaving = A parte de membros não soube que uma conta pediu para ser excluída, ou que cancelou a exclusão. Os papéis da conta ainda podem ser alterados embora devessem estar congelados. Ou continuam congelados embora não devessem.
refusal-by-remember-who-signed-up = A parte de membros não soube o nome de alguém que se cadastrou. Os projetos em que essa pessoa entra a listam sem nome.
refusal-by-restyle-quotation-marks-of-project = Nem todas as aspas de uma obra foram trocadas para o novo estilo.
refusal-by-scenes-remember-projects-of-ideas = A parte de cenas não soube a qual projeto uma nova ideia pertence. Então uma cena de outro projeto pode vincular essa ideia.
refusal-by-scenes-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de cenas. As pessoas erradas podem ler ou escrever as cenas do projeto, ou editá-las juntas ao vivo.
refusal-by-scenes-remember-standing = A parte de cenas não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. As cenas dele podem ser mostradas enquanto ele está na lixeira, ou não ser mostradas depois que foi restaurado.
refusal-by-statistics-remember-roles = Uma mudança nos membros de um projeto não chegou à parte de estatísticas. As contagens de palavras do projeto podem ser mostradas às pessoas erradas.
refusal-by-statistics-remember-standing = A parte de estatísticas não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. As contagens de palavras dele podem ser mostradas enquanto ele está na lixeira, ou não ser mostradas depois que foi restaurado.
refusal-by-tell-outline-state = Uma mudança numa estrutura não foi comunicada às outras partes.
refusal-by-trash-remember-roles = Uma mudança nos membros de um projeto não chegou à parte da lixeira. A lixeira do projeto pode ser mostrada às pessoas erradas.
refusal-by-trash-remember-standing = A parte da lixeira não soube que um projeto foi criado, movido para a lixeira, restaurado ou excluído. A lixeira dele pode ser mostrada enquanto o projeto está na lixeira, ou não ser mostrada depois que foi restaurado.
refusal-by-unlink-deleted-idea = Uma ideia excluída não pôde ser desvinculada das cenas dela.
refusal-by-unpin-deleted-idea = Uma ideia excluída não pôde ser tirada de um quadro.
refusal-by-withdraw-invitation-if-project-gone = Um convite não foi retirado, embora o projeto dele tenha sido excluído nesse meio-tempo. O link dele ainda pode ser usado para aceitá-lo.
refusal-by-withdraw-invitations-of-deleted-project = Os convites abertos para um projeto excluído não foram retirados. Os links deles ainda podem ser usados para aceitá-los.
missing = Não há nada tecido neste endereço.
not-found-hint = Talvez tenha sido excluído, ou o endereço não esteja certo.
not-found-to-projects = Para os seus projetos

moment =
    { $day } de { $month ->
        [1] jan.
        [2] fev.
        [3] mar.
        [4] abr.
        [5] mai.
        [6] jun.
        [7] jul.
        [8] ago.
        [9] set.
        [10] out.
        [11] nov.
       *[12] dez.
    } de { $year }, { $hour }:{ $minute }

day =
    { $day } de { $month ->
        [1] jan.
        [2] fev.
        [3] mar.
        [4] abr.
        [5] mai.
        [6] jun.
        [7] jul.
        [8] ago.
        [9] set.
        [10] out.
        [11] nov.
       *[12] dez.
    } de { $year }

deletion-pending-heading = Sua conta será excluída
deletion-pending-asked = Você pediu isso em { $asked }. Em { $until }, sua conta e os projetos dos quais só você é membro serão excluídos de vez.
deletion-pending-nothing-lost = Até lá, nada se perde. Se você mantiver sua conta, continua conectado e encontra cada projeto como o deixou.
deletion-pending-keep = Manter minha conta
deletion-pending-let-go = Sair e deixar que seja excluída
deletion-pending-by-the-operator = O operador desta instância do Weaveling agendou a exclusão da sua conta para { $until }. Fale com ele se quiser mantê-la.
deletion-pending-sign-out = Sair
your-account-heading = Sua conta
your-account-delete-heading = Excluir esta conta
your-account-delete-hint = Sua conta e tudo o que pertence a ela são excluídos de vez após 30 dias.
your-account-delete = Excluir esta conta…
your-account-delete-question = Excluir sua conta?
your-account-delete-kept = Você sai de todos os lugares na hora. Sua conta e seu trabalho são mantidos por 30 dias, até { $until }. Entre antes disso para manter tudo. Depois disso, tudo some de vez.
your-account-delete-alone = Os projetos dos quais só você é membro também são excluídos.
your-account-delete-comments = Apagar meus comentários
your-account-delete-comments-hint = Senão, ficam com os autores, sem o seu nome. Os apagados aparecem como “Comentário apagado”, e as respostas dos outros ficam.
your-account-delete-password = Sua senha, para termos certeza de que é você
your-account-keep = Manter minha conta
your-account-delete-confirm = Excluir minha conta
your-account-hand-over-heading = Passe estes projetos adiante primeiro
your-account-hand-over-hint = Você é a única pessoa dona de projetos dos quais outras pessoas também são membros. Torne uma delas dona, ou exclua o projeto. Depois você poderá excluir sua conta.
your-account-hand-over-members = Membros
your-account-hand-over-close = Fechar

sign-in-heading = Entrar
sign-in-email = E-mail
sign-in-password = Senha
sign-in-confirm = Entrar
passkey-sign-in = Entrar com uma chave de acesso
passkey-or-password = ou com sua senha
passkey-not-touched = Nenhuma chave de acesso foi usada. Tente de novo ou entre com sua senha.
passkey-failed = Seu navegador não conseguiu pedir uma chave de acesso. Entre com sua senha.
sign-out = Sair
refused-email-malformed = Isso não é um e-mail como nome@exemplo.com.
refused-email-too-long = Um e-mail pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-account-name-blank = Uma conta precisa de um nome.
refused-account-name-control-character = Um nome não pode conter caracteres de controle.
refused-account-name-too-long = Um nome pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-password-too-short = Uma senha precisa de pelo menos { $min } caracteres; esta tem { $actual }.
refused-password-too-long = Uma senha pode ter no máximo { $max } caracteres; esta tem { $actual }.
refused-verification-code-wrong = Esse código está errado ou não é mais válido. Peça um novo se precisar.
refused-sign-in-refused = O e-mail ou a senha estão incorretos.
refused-address-not-verified = Este e-mail ainda não foi confirmado. Digite o código que enviamos para ele.
refused-not-signed-in = Entre primeiro.
sign-up-heading = Criar conta
sign-up-name = Seu nome
sign-up-password-hint = Pelo menos 12 caracteres.
sign-up-confirm = Criar conta
sign-up-instead = Ainda não tem conta? Crie uma
sign-in-instead = Já tem conta? Entre
set-up-heading = Configurar esta instância do Weaveling
set-up-hint = Esta instância do Weaveling ainda não tem operador. Crie uma conta com o código do log do servidor. Assim que seu endereço for confirmado, você passa a ser o operador dela.
set-up-code = Código do log do servidor
invitation-accept-heading = Você recebeu um convite
invitation-accept-hint = Escolha seu nome e uma senha. Sua conta usará o e-mail para o qual o convite foi enviado.
invitation-signed-in = Você entrou como { $email }. Aceite o convite para participar do projeto.
invitation-accept = Aceitar
invitation-accepted = Convite aceito. O projeto vai aparecer na sua lista em instantes.
invitation-decline = Recusar
invitation-declined = Você recusou o convite.
invitation-decline-instead = Recusar o convite
invitation-declined-heading = Convite recusado
invitation-declined-hint = Você o recusou. Quem convidou você verá isso, e o link não funciona mais.
notifications = Notificações
notifications-waiting = { $count ->
        [one] Notificações: { $count } nova
       *[other] Notificações: { $count } novas
    }
notifications-none = Nada de novo agora.
notifications-more = Mais { $count } aguardam. Dispense algumas para vê-las.
ago-just-now = agora mesmo
ago-minutes = há { $minutes } min
ago-hours = há { $hours } h
notice-invitation-by = { $by } convida você para { $project } como { $role ->
        [owner] dono(a)
        [author] autor(a)
       *[reader] leitor(a)
    }.
notice-invitation = Você foi convidado(a) para { $project } como { $role ->
        [owner] dono(a)
        [author] autor(a)
       *[reader] leitor(a)
    }.
notice-invitation-until = Aberto até { $day }
notice-mentioned-open = Ver o comentário
notice-shared-read = Ler a cópia
notice-comments-given-by = { $by } deixou { $given } em uma cópia de leitura de { $project }.
notice-comments-given = Alguém deixou { $given } em uma cópia de leitura de { $project }.
notice-comments-given-comments = { $count ->
        [one] { $count } comentário
       *[other] { $count } comentários
    }
notice-comments-open = Ver o retorno
notice-replied-by = { $by } respondeu a um comentário em { $project }.
notice-replied = Alguém respondeu a um comentário em { $project }.
notice-replied-open = Ver a conversa
notice-not-delivered-open-copy = Abrir a cópia de leitura
notice-not-delivered-open-invitations = Abrir os convites
notification-settings-heading = Configurações de notificação
notification-settings-lead = Escolha como você fica sabendo de cada tipo de aviso.
notification-settings-kinds = Do que você é avisado
notification-settings-mail-to = O e-mail vai para { $email }, o endereço com que você entra.
notification-settings-mentioned = Alguém menciona você
notification-settings-mentioned-hint = Em um comentário ou uma resposta
notification-settings-comments = Retorno sobre algo que você acompanha
notification-settings-comments-hint = Comentários para os membros e para os leitores. Você acompanha automaticamente o que cria.
notification-settings-replied = Respostas em algo que você acompanha
notification-settings-replied-hint = Nos seus comentários, e onde você respondeu
notification-settings-shared = Algo é compartilhado com você
notification-settings-shared-hint = Uma cópia de leitura, por um link feito para o seu endereço
notification-settings-invited = Você é convidado para um projeto
notification-settings-invited-hint = Ele sempre espera sua resposta no sino
notification-settings-role = Seu papel muda
notification-settings-role-hint = Em um projeto do qual você faz parte
notification-settings-saved = Salvo.
blocked-heading = Bloqueado
blocked-lead = O que não pode chegar até você e como permitir de novo.
blocked-projects = Projetos que não podem convidar você
blocked-projects-none = Nenhum ainda. Você pode bloquear um projeto ao recusar o convite dele.
blocked-projects-hint = Não pode convidar você nem compartilhar nada com você
blocked-projects-allow = Permitir de novo
blocked-projects-allowed = O projeto pode convidar você de novo.
blocked-mail = E-mails desta instância
blocked-mail-stopped = Nenhum e-mail de { $instance }
blocked-mail-hint = Ninguém aqui pode fazer você receber e-mails. Os e-mails que você mesmo pede continuam chegando.
blocked-mail-allow = Voltar a me enviar e-mails
blocked-mail-allowed = Você volta a receber e-mails desta instância do Weaveling.
blocked-address-title = Deixe um projeto convidar você de novo
blocked-address-hint = Você pediu a um projeto, num e-mail dele, que não convidasse você de novo? Informe o endereço para o qual ele escreveu e enviaremos a ele um link para o que ele bloqueia.
blocked-address-email = Seu endereço
blocked-address-ask = Envie-me um link
blocked-address-account = Tem uma conta com este endereço? Os bloqueios dela ficam em Sua conta › Bloqueados.
blocked-address-sign-in = Entrar
blocked-address-mailed-title = Confira seu e-mail
blocked-address-mailed = Enviamos um link para { $address }. Ele abre o que este endereço bloqueia aqui e vale por um dia.
blocked-address-mailed-nothing = Nada depois de alguns minutos? Olhe no spam e peça de novo.
blocked-address-mail-again = Enviar de novo
blocked-address-another = Outro endereço
blocked-address-listed-title = O que seu endereço bloqueia
blocked-address-listed-lead = O que não pode chegar ao endereço para o qual este link foi enviado, e como permitir de novo.
blocked-address-projects-none = Nenhum. Um projeto é bloqueado pelo link num e-mail dele, ao pedir para ser esquecido.
blocked-address-nowhere-title = Este link não funciona mais
blocked-address-nowhere = Um link para o que seu endereço bloqueia vale por um dia, e só inteiro. Peça um novo ou copie-o de novo do e-mail.
blocked-address-ask-anew = Pedir um novo link
notification-way-bell = Sino
notification-way-mail = E-mail
notification-way-both = Sino e e-mail
notification-way-nothing = Nada
notice-invitation-unnamed-project = um projeto
notice-invitation-join = Entrar
notice-invitation-decline = Recusar
notice-invitation-decline-asked = Recusar o convite?
notice-block-project = Não me convidar mais para este projeto
notice-back = Voltar
notice-block-offer = Não me convidar mais…
notice-block-asked = Impedir que este projeto convide você de novo? A notificação é fechada junto.
notice-block-confirm = Não me convidar mais
notice-invitation-joined = Você entrou em { $project }. Ele vai aparecer na sua lista em instantes.
notice-invitation-declined = Você recusou o convite para { $project }.
notice-not-delivered-shared-copy = uma cópia de leitura
notice-not-delivered-shared = O convite para { $to } para { $copy } de { $project } não pôde ser entregue. Passe o link você mesmo.
notice-not-delivered-invitations = os convites
notice-not-delivered-invited-project = O convite para { $to } para { $project } não pôde ser entregue. Retire-o em { $invitations } e convide de novo mais tarde.
notice-not-delivered-invited-instance = O convite para { $to } para esta instância do Weaveling não pôde ser entregue. Retire-o em { $invitations } e convide de novo mais tarde.
notice-shared-copy = uma cópia de leitura
notice-shared-by = { $by } compartilha { $copy } de { $project } com você.
notice-shared = Alguém compartilha { $copy } de { $project } com você.
notice-mentioned-comment = em um comentário
notice-mentioned-by = { $by } mencionou você { $comment } em { $project }.
notice-mentioned = Mencionaram você { $comment } em { $project }.
notice-unnamed-project = um projeto
notice-role-changed-by = { $by } mudou seu papel em { $project } para { $role ->
        [owner] dono(a)
        [author] autor(a)
       *[reader] leitor(a)
    }.
notice-role-changed = Seu papel em { $project } agora é { $role ->
        [owner] dono(a)
        [author] autor(a)
       *[reader] leitor(a)
    }.
code-heading = Confirme seu e-mail
code-sent = Enviamos um código para { $email }.
code-field = Código
code-confirm = Confirmar
code-again = Enviar um código novo
code-sent-again = Um código novo está a caminho.
code-confirmed = Seu e-mail está confirmado. Você já pode entrar.
code-enter = Digitar o código
unreachable-heading = Não foi possível acessar o servidor
try-again = Tentar de novo
account-menu = Conta: { $name }
reset-instead = Esqueceu a senha?
reset-heading = Criar uma senha nova
reset-ask = Enviar um código
reset-password = Senha nova
reset-confirm = Salvar a senha nova
reset-done = Sua senha nova está salva. Você já pode entrar com ela.
back-to-sign-in = Voltar para entrar
refused-too-many-tries =
    { $minutes ->
        [one] Tentativas demais. Espere um minuto antes de tentar de novo.
       *[other] Tentativas demais. Espere { $minutes } minutos antes de tentar de novo.
    }
refused-limit-reached = Não cabe mais nada aqui. Cabem no máximo { $most }.
refused-too-often =
    { $minutes ->
        [one] Você acabou de fazer isso muitas vezes. Espere um minuto.
       *[other] Você acabou de fazer isso muitas vezes. Espere { $minutes } minutos.
    }
refused-operator-code-wrong = Este não é o código que o servidor escreveu no log.
account-menu-operator = Gerenciar instância
path-account = Sua conta
path-person = Pessoa
person-not-there-heading = Ninguém para ver
person-not-there = Esta pessoa não existe, ou vocês não compartilham nenhum projeto.
person-more-later = Mais sobre as pessoas com quem você escreve virá aqui.
security-heading = Segurança
security-hint = Como você entra nesta instância do Weaveling.
security-second-step = Segunda etapa
security-second-step-hint = Depois da sua senha, o Weaveling pode pedir uma segunda etapa, para que só a senha não baste para entrar.
security-second-step-on = Ativa desde { $when }
security-second-step-off = Desativada
security-ways = Formas de entrar
security-ways-none = Por enquanto, só a sua senha.
security-mark-alone = entra sozinha
security-mark-second-step = segunda etapa
security-app = App autenticador
security-app-on-since = Ativado desde { $when }
security-app-actions = Ações para o app autenticador
security-codes = Códigos de recuperação
security-codes-left = Restam { $left } de 10
security-set-up-app = Configurar um app autenticador
security-password = Sua senha, para ter certeza de que é você
security-key-named = Chave de segurança “{ $name }”
security-key-added = Adicionada em { $when }
security-key-actions = Ações para { $name }
security-add-key = Adicionar uma chave de segurança
key-name = Nome
key-name-example = YubiKey azul
key-made-heading = Sua chave foi criada
key-made-hint = Seu navegador a registrou. Dê a ela um nome que você reconheça. Você vai usá-la como segunda etapa depois da sua senha.
key-made-dismiss = Não adicionar
key-made-done = Adicionar a chave
key-added = A chave foi adicionada. Você saiu em todos os outros lugares.
key-added-with-codes = A chave foi adicionada, e entrar agora pede uma segunda etapa. Você saiu em todos os outros lugares.
key-not-made = Nenhuma chave foi criada.
key-held-here = Esta chave já está adicionada à sua conta.
key-failed = Seu navegador não conseguiu criar uma chave. Tente outro navegador ou outra chave.
key-rename = Renomear
key-rename-heading = Renomear “{ $name }”
key-rename-confirm = Salvar
key-remove = Remover
key-remove-heading = Remover “{ $name }”?
key-remove-hint = Você não pode mais entrar com esta chave e sai em todos os outros lugares.
key-remove-confirm = Remover
key-removed = A chave foi removida. Você saiu em todos os outros lugares.
security-passkey-named = Chave de acesso “{ $name }”
security-add-passkey = Adicionar uma chave de acesso
security-new-passkey = Chave de acesso
security-new-key = Chave de segurança
security-welcome = Sua conta está pronta. Uma chave de acesso ou um segundo passo pode ser adicionado agora, ou a qualquer momento depois nesta página.
security-welcome-later = Agora não, me leve aos meus projetos
key-promote = Usar como chave de acesso
key-promote-heading = Tornar “{ $name }” uma chave de acesso
key-promote-hint = A chave é configurada de novo como chave de acesso, para poder fazer você entrar sozinha. Seu navegador pede que você a toque, e o PIN dela ou sua digital. Depois ela substitui a chave como está agora. Se era sua única segunda etapa, entrar não pede mais nenhuma, seus códigos de recuperação deixam de funcionar e você sai em todos os outros lugares.
key-promote-confirm = Tornar chave de acesso
key-promoted = A chave agora é uma chave de acesso e faz você entrar sozinha.
key-demote = Usar como segunda etapa
key-demote-heading = Usar “{ $name }” como segunda etapa
key-demote-hint = A chave de acesso não faz mais você entrar sozinha. Ao entrar, primeiro é pedida sua senha, depois a chave. Você sai em todos os outros lugares.
key-demote-confirm = Usar como segunda etapa
key-demoted = A chave de acesso agora é sua segunda etapa.
key-demoted-with-codes = A chave de acesso agora é sua segunda etapa, e ao entrar ela é pedida depois da sua senha. Você saiu em todos os outros lugares.
two-step-unavailable = Esta instância do Weaveling ainda não oferece o login em duas etapas. Peça a quem a opera que o configure.
two-step-set-up-anew = Configurar de novo
two-step-set-up-heading = Configurar o login em duas etapas
two-step-set-up-hint = Depois da sua senha, o Weaveling vai pedir um código de um app no seu celular.
two-step-scan = 1 · Escaneie isto com seu app autenticador
two-step-qr = Código QR para seu app autenticador
two-step-cannot-scan = Não consegue escanear? Digite esta chave:
two-step-copy-key = Copiar chave
two-step-code = 2 · Digite o código que seu app mostra
two-step-cancel = Cancelar
two-step-confirm = Confirmar
two-step-nothing-yet = Nada muda até que este código seja confirmado.
two-step-on-now = O login em duas etapas está ativado. Você saiu de todos os outros lugares.
two-step-codes-heading = Guarde estes códigos de recuperação
two-step-codes-hint = Se você perder seu celular, pode usar cada código uma vez no lugar do código do app. Eles só são mostrados agora.
two-step-codes-download = Baixar como texto
two-step-codes-copy = Copiar
two-step-codes-print = Imprimir
two-step-codes-kept = Eu os guardei em um lugar seguro
two-step-done = Concluir
copy-done = Copiado
copy-refused = Não foi possível copiar
second-step-code = O código que seu app mostra para o Weaveling
second-step-confirm = Confirmar
second-step-key-touch = Toque na sua chave de segurança.
second-step-key-use = Usar a chave
second-step-key-not-touched = Nenhuma chave foi tocada. Tente de novo ou use outro jeito.
second-step-key-failed = Seu navegador não conseguiu pedir a chave. Use outro jeito.
second-step-another-way = Usar outro jeito
second-step-first-from-now-on = Usar este jeito primeiro de agora em diante
another-way-heading = Outro jeito
another-way-hint = Escolha como confirmar que é você desta vez.
another-way-key = Chave de segurança
another-way-key-hint = Toque na sua chave
another-way-app = App autenticador
another-way-app-hint = Digite o código que ele mostra
another-way-recovery = Código de recuperação
another-way-recovery-hint = Cada código funciona uma vez
another-way-asked-first = Pedido primeiro agora
security-preferred-way = Pedir primeiro
security-preferred-key = Uma chave de segurança
security-preferred-key-hint = Tocar na chave
security-preferred-app = O app autenticador
security-preferred-app-hint = Digitar o código que ele mostra
security-preferred-last-used = O que usei por último
security-preferred-last-used-hint = A forma que você usou da última vez, em qualquer dispositivo
second-step-recovery-code = Um dos seus códigos de recuperação
second-step-recovery-hint = Cada código funciona uma vez. Maiúsculas ou minúsculas, com ou sem hífen.
second-step-no-codes = Sem códigos e sem celular? Quem opera esta instância do Weaveling pode desativar o login em duas etapas para você.
second-step-not-you = não é você?
second-step-ran-out = O login demorou demais. Entre de novo.
recovery-note = Você entrou com um código de recuperação; restam { $left }. Perdeu o celular?
recovery-note-last = Esse era seu último código de recuperação. Crie novos, ou configure de novo o login em duas etapas, antes de sair.
recovery-note-set-up-anew = Configurar de novo o login em duas etapas
two-step-draw-codes = Criar códigos novos
two-step-draw-codes-hint = Os códigos novos substituem os antigos, que deixam de funcionar.
two-step-codes-drawn = Novos códigos de recuperação foram criados. Os antigos não funcionam mais.
two-step-turn-off = Desativar
two-step-turn-off-hint = Entrar não pede mais um código do seu app, e você sai em todos os outros lugares. Se nenhuma chave estiver configurada como segunda etapa, seus códigos de recuperação também deixam de funcionar.
two-step-set-up-password-hint = Digite primeiro sua senha. Depois você vê o código para adicionar ao seu app. Configurar de novo substitui o app que você usa agora e seus códigos de recuperação.
security-add-passkey-hint = Digite primeiro sua senha. Depois seu navegador pede a chave de acesso.
security-add-key-hint = Digite primeiro sua senha. Depois seu navegador pede a chave.
security-password-go-on = Continuar
two-step-turned-off = O login em duas etapas está desativado. Você saiu de todos os outros lugares.
instance-account-two-step = Login em duas etapas
instance-account-ways-in = Formas de entrar
instance-account-actions = Ações para { $name }
instance-ways-dialog = Como { $name } entra
instance-ways-password = Senha
instance-ways-password-hint = Definida no cadastro, alterada por uma redefinição de senha
instance-ways-always-kept = não pode ser removida
instance-ways-signs-in-alone = entra sozinha
instance-ways-second-step = segundo passo
instance-ways-remove = Remover
instance-ways-remove-named = Remover { $name }
instance-ways-turn-off = Desativar
instance-ways-turn-off-app = Desativar o app
instance-ways-removing = Remover “{ $name }”
instance-ways-turning-off = Desativar o app autenticador
instance-ways-still-password = { $name } continua entrando com a senha. Todas as sessões são encerradas.
instance-ways-still-second-step = { $name } continua entrando com a senha e um segundo passo. Todas as sessões são encerradas.
instance-ways-password-alone = { $name } vai entrar só com a senha até configurar um segundo passo de novo. Os códigos de recuperação deixam de valer e todas as sessões são encerradas.
instance-ways-make-sure = Antes, confirme fora do Weaveling que é mesmo essa pessoa pedindo. O histórico da conta mostra que foi você.
instance-ways-keep = Manter
instance-ways-remove-passkey = Remover a chave de acesso
instance-ways-remove-key = Remover a chave
instance-ways-close = Fechar
operator-heading = Gerenciar instância
operator-you-are = Você é quem opera esta instância do Weaveling.
operator-become-heading = Tornar-se o operador
operator-become-hint = Digite o código que o servidor escreveu no log ao iniciar.
operator-code = Código
operator-become-confirm = Tornar-me o operador
operator-no-accounts = Esta instância do Weaveling não tem contas, então não tem operador.
refused-account-locked = Esta conta está bloqueada.
refused-not-an-operator = Só quem opera esta instância do Weaveling pode fazer isso.
refused-operator-cannot-be-locked = Quem opera a instância não pode ser bloqueado.
refused-lock-reason-blank = Bloquear uma conta exige um motivo.
refused-lock-reason-control-character = Um motivo não pode conter caracteres de controle.
refused-lock-reason-too-long = Um motivo pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-account-id-invalid = Esse não é um identificador de conta válido.
refused-account-not-found = Essa conta não existe.
instance-sections = Seções
instance-accounts-heading = Contas
instance-accounts-more = Mostrar mais
instance-account-signed-up = Cadastrada em { $when }
instance-account-unverified = Endereço não confirmado
instance-invitations-heading = Convites
instance-invite-confirm = Convidar
instance-invite-emails = Endereços de e-mail
instance-invite-emails-hint = Separe-os com vírgulas ou espaços, ou cole uma lista. Cada um recebe um convite próprio.
instance-invitation-withdraw = Retirar
instance-invitation-invite-again = Convidar de novo
instance-invitations-none = Ninguém está convidado no momento.
instance-invitations-more = Mostrar mais convites
instance-invitation-issued = Convidado em { $when }
instance-invitation-open = Aberto até { $when }
instance-invitation-expired = Expirou em { $when }
instance-invitation-declined-address-has-account = Não é preciso: este e-mail já tem uma conta
instance-invitation-declined-turned-down = Recusado
instance-account-operator = Opera a instância
instance-account-locked = Bloqueada desde { $when }
instance-account-lock = Bloquear…
instance-account-unlock = Desbloquear
instance-account-leaving = Será excluída em { $when }
instance-account-delete = Excluir a conta…
instance-account-keep = Manter esta conta
instance-delete-dialog = Excluir a conta de { $name }?
instance-delete-hint = { $name } sai de todos os lugares e não consegue entrar. A conta é mantida por 30 dias, até { $until }, e até lá você pode mantê-la. Depois disso, ela é excluída junto com os projetos dos quais só essa pessoa é membro. Antes, confirme fora do Weaveling que isso é desejado. O histórico da conta mostra que foi você.
instance-delete-hand-over = { $name } é a última pessoa dona de projetos dos quais outras pessoas são membros. Primeiro, essa pessoa precisa passá-los adiante.
instance-delete-confirm = Excluir a conta
instance-lock-dialog = Bloquear { $name }
instance-lock-hint = { $name } sai da sessão na hora e não pode entrar de novo até a conta ser desbloqueada. O motivo fica salvo com o bloqueio e aparece aqui.
instance-lock-reason = Motivo
instance-lock-confirm = Bloquear
refused-last-operator = O último operador não pode abrir mão do papel, senão ninguém poderia gerenciar esta instância do Weaveling.
refused-operator-address-not-verified = Só uma conta com endereço confirmado pode operar a instância.
refused-locked-cannot-become-operator = Uma conta bloqueada não pode operar a instância.
refused-signing-up-by-invitation-only = Nesta instância do Weaveling só é possível criar uma conta por convite.
refused-invitation-invalid = O link deste convite é inválido ou não funciona mais.
refused-invitation-expired = Este convite expirou. Peça um novo.
refused-invitation-paused = O projeto deste convite está na lixeira. O convite poderá ser aceito assim que o projeto for restaurado.
refused-email-address-has-account = Este e-mail já tem uma conta. Entre com ela.
refused-invitation-for-another-address = Este convite foi enviado para outro endereço. Entre com esse endereço para aceitá-lo.
refused-invitation-not-by-an-operator = Nesta instância do Weaveling só é possível criar uma conta com um convite de quem a opera. Peça que convide você.
refused-totp-unavailable = Esta instância do Weaveling ainda não oferece o login em duas etapas. Peça a quem a opera que o configure.
refused-totp-nothing-being-set-up = É preciso começar de novo a configurar o login em duas etapas.
refused-totp-code-wrong = Esse não é o código que seu app mostra. Espere o próximo e tente de novo.
refused-recovery-code-wrong = Esse não é um dos seus códigos de recuperação, ou ele já foi usado.
refused-no-second-factor = Esta conta não tem login em duas etapas.
refused-keys-unavailable = Esta instância do Weaveling ainda não pode adicionar chaves. Peça a quem a opera que defina o endereço público dela.
refused-no-key-being-added = É preciso começar de novo a adicionar a chave.
refused-no-key-being-asked = É preciso começar de novo a pedir a chave.
refused-key-refused = A resposta do seu navegador não criou uma chave para esta instância do Weaveling. Tente de novo.
refused-key-held-already = Esta chave já pertence a uma conta.
refused-no-such-key = Esta conta não tem essa chave.
refused-key-id-invalid = Esse não é um identificador de chave válido.
refused-key-name-taken = Outra das suas chaves já tem este nome.
refused-key-name-blank = Uma chave precisa de um nome.
refused-key-name-control-character = O nome de uma chave não pode conter caracteres de controle.
refused-key-name-too-long = O nome de uma chave pode ter no máximo { $max } caracteres; este tem { $actual }.
refused-too-many-keys = Uma conta tem no máximo 20 chaves. Remova uma primeiro.
refused-password-wrong = Essa não é a sua senha.
refused-projects-to-hand-over = Você é a última pessoa dona de projetos dos quais outras pessoas são membros. Primeiro, torne outra pessoa dona de cada um.
refused-no-deletion-pending = Não há exclusão pendente para esta conta.
refused-deletion-asked-by-the-operator = O operador desta instância do Weaveling pediu a exclusão desta conta, então só o operador pode cancelá-la.
refused-preferred-way-unknown = Escolha o app, uma chave ou a forma que você usou da última vez.
refused-key-role-unknown = Uma chave é ou uma chave de acesso ou uma segunda etapa.
instance-account-appoint = Tornar operador
instance-account-dismiss = Tirar o papel de operador
instance-appoint-dialog = Tornar { $name } operador
instance-appoint-hint = { $name } poderá então gerenciar esta instância do Weaveling como você: listar as contas, bloqueá-las e desbloqueá-las, e nomear e dispensar operadores.
instance-appoint-confirm = Tornar operador
instance-dismiss-dialog = Tirar o papel de operador de { $name }
instance-dismiss-hint = { $name } não poderá mais gerenciar esta instância do Weaveling.
instance-dismiss-yourself-hint = Você não poderá mais gerenciar esta instância do Weaveling, e só outro operador poderá devolver o papel.
instance-dismiss-confirm = Tirar o papel
refused-public-url-missing = Esta instância do Weaveling não sabe onde é servida, então seus convites não levariam a lugar nenhum. Peça a quem a opera para definir seu endereço público.
refused-invitation-id-invalid = Esse não é um identificador de convite válido.
refused-invitation-not-found = Esse convite não existe.
refused-invitation-already-accepted = Este convite já foi aceito.
refused-too-late-to-try-again = Esta mudança é antiga demais para ser tentada de novo.
refused-listener-invalid = Esse não é um nome de receptor válido.
refused-rebuild-unknown-list = Essa lista não existe.
refused-rebuild-already-running = Esta lista já está sendo reconstruída.

members-link = Membros
members-link-of = Membros: { $names }
share = Compartilhar
share-title = Compartilhar “{ $project }”
share-people = Quem tem acesso
share-invited = Convites
share-all-members = Todos os membros e convites
members-heading = Membros
members-hint = Quem pode ler e escrever neste projeto.
members-you = (você)
members-unnamed = Nome ainda desconhecido
presence-here = Escrevendo aqui
presence-writing = { $name } está escrevendo aqui
formatting = Formatação
formatting-bold = Negrito
formatting-italic = Itálico
formatting-quote = Aspas
formatting-clear = Remover formatação
formatting-link = Link
formatting-comment = Comentar (Ctrl+Alt+M)
formatting-link-address = Endereço do link
formatting-link-set = Criar link
formatting-link-remove = Remover link
formatting-link-refused = Só endereços da web e de e-mail podem ser links.
figure-toolbar = Imagem
figure-small = Pequena
figure-medium = Média
figure-full = Largura total
figure-remove = Remover imagem
figure-missing = Imagem indisponível
figure-caption = Legenda
image-uploading = Enviando { $name }…
image-choice-title = Inserir uma imagem
image-choice-whose = De quem são as imagens
image-choice-project = Este projeto
image-choice-mine = Minhas imagens
image-choice-upload = Enviar nova…
image-choice-none = Ainda não há imagens.
image-choice-more = Mostrar mais
image-choice-cancel = Cancelar
image-choice-delete = Excluir esta imagem
image-choice-delete-asking = Excluir esta imagem de vez?
image-choice-delete-confirm = Excluir
image-choice-delete-keep = Manter
image-choice-in-use = Esta imagem ainda é usada em:
image-choice-in-use-hint = Remova-a de lá primeiro e depois exclua-a.
image-choice-in-copy-hint = Uma cópia de leitura mantém suas imagens até ser excluída.
image-choice-here = Imagem enviada em { $when }
image-choice-own = Sua própria imagem, enviada em { $when }
image-choice-elsewhere = Imagem em { $project }, enviada em { $when }
image-choice-elsewhere-unnamed = Imagem em outro projeto, enviada em { $when }
image-copying = Adicionando a imagem…
adding-insert = Inserir
adding-image = Imagem…
members-role-owner = Dono(a)
members-role-author = Autor(a)
members-role-reader = Leitor(a)
roles-changed = Seu papel foi alterado para { $role }.
members-invite-someone = Convidar alguém
members-role-owner-may = Convida, muda os papéis e exclui o projeto.
members-role-author-may = Lê e escreve.
members-role-reader-may = Só lê.
members-role-of = Papel de { $name }
members-remove = Remover
members-leave = Sair
members-sections = Seções
members-people = Pessoas
members-invited = Convites
members-invite-as = Como
members-invite-people = Endereços de e-mail ou pessoas com quem você trabalha
members-invite-people-hint = Separe os endereços com vírgulas ou espaços. As pessoas com quem você trabalha são avisadas por notificação; seus endereços nunca são mostrados.
members-worked-with = Pessoas com quem você trabalha
members-worked-with-in = Com você em { $projects }
members-only-owner = Dono(a), a única pessoa
members-last-owner-heading = Você é a única pessoa dona
members-last-owner-hint = Antes de sair, torne outra pessoa dona. Senão ninguém poderia convidar, mudar os papéis ou mover este projeto para a lixeira.
members-new-owner = Nova pessoa dona
members-candidate = { $name } ({ $role })
members-stay = Ficar
members-hand-over = Passar e sair
members-alone-heading = Não há mais ninguém
members-alone-hint = Este projeto não tem outros membros, então, se você sair, não sobra ninguém nele. Mova-o para a lixeira em vez disso, onde pode ser restaurado por 30 dias, ou convide alguém e passe para essa pessoa primeiro.
members-trash-project = Mover o projeto para a lixeira

decimal-point = { "," }
size-bytes = { $amount }{ "\u00A0" }B
size-kilobytes = { $amount }{ "\u00A0" }KB
size-megabytes = { $amount }{ "\u00A0" }MB
size-gigabytes = { $amount }{ "\u00A0" }GB
size-terabytes = { $amount }{ "\u00A0" }TB

refused-asset-id-invalid = Esse não é um identificador de imagem válido.
refused-asset-not-an-image = Este arquivo não é uma imagem que o Weaveling possa usar. Envie uma imagem JPEG, PNG, GIF ou WebP.
refused-asset-image-unreadable = Não foi possível ler esta imagem. Talvez ela esteja danificada.
refused-asset-image-too-large = Esta imagem é grande demais. Ela pode ter no máximo 50 megapixels, e nenhum lado com mais de 16.384 pixels.
refused-asset-limit-reached =
    { $bound ->
        [upload] Uma imagem pode ter no máximo { $most }.
        [instance] Esta instância do Weaveling não tem mais espaço para esta imagem. Ela ocupa { $used } de { $most }. Peça mais espaço a quem a gerencia.
        [account] Você não tem mais espaço para esta imagem. Você ocupa { $used } de { $most }. Exclua o que não precisa mais em Armazenamento, na sua conta.
        [project] Este projeto não tem mais espaço para esta imagem. Ele ocupa { $used } de { $most }. Exclua as imagens que ele não usa mais, ou peça mais espaço a quem gerencia esta instância do Weaveling.
       *[other] Não há mais espaço para esta imagem.
    }
refused-asset-no-account = Só uma conta conectada pode ter imagens próprias.
refused-asset-limit-uncountable = Esse limite é grande demais.
refused-asset-sort-unknown = A lista não pode ser ordenada assim.
refused-asset-type-unknown = Arquivos desse tipo não podem ser listados.
refused-image-from-elsewhere = Uma imagem de outro lugar foi deixada de fora. Só são levadas as imagens que você copiou dos seus próprios projetos.
refused-asset-cursor-invalid = A lista não pode continuar a partir daí. Carregue-a de novo.

storage-heading = Armazenamento
storage-used = { $used } de { $most } usados
storage-used-unbounded = { $used } usados
storage-lead = Todas as mídias que você enviou, para projetos e como suas.
storage-hint = Exclua o que não precisa mais para liberar espaço.
storage-sort = Ordenar por
storage-sort-newest = Mais recentes primeiro
storage-sort-largest = Maiores primeiro
storage-media = Suas mídias
storage-none = Você ainda não enviou nada.
storage-own = Seu próprio arquivo
storage-in-project = Em { $project }
storage-in-a-project = Em um projeto
storage-detail = { $size } · enviada em { $when }
storage-more = Mostrar mais
storage-view = Ver maior
storage-view-close = Fechar
storage-used-in = Usado em
storage-use-picture = Sua foto da conta
storage-use-other = Algo que esta versão não conhece
storage-use-finding = Procurando a cena…
storage-use-scene-closed = Uma cena que você não pode abrir
storage-use-reading-copy = Cópia de leitura “{ $name }”
storage-use-reading-copy-until = Cópia de leitura “{ $name }”, excluída em { $day }
storage-use-finding-copy = Procurando a cópia de leitura…
storage-use-reading-copy-closed = Uma cópia de leitura que você não pode abrir
storage-delete = Excluir
storage-mark-picture = imagem da sua conta
storage-mark-in-use = em uso
storage-mark-read-only = somente leitura
storage-delete-heading = Excluir este arquivo?
storage-delete-hint = O arquivo é excluído para sempre. Isso não pode ser desfeito.
storage-delete-confirm = Excluir o arquivo

size-unit-megabytes = MB
size-unit-gigabytes = GB
instance-storage-hint = Quanto espaço as mídias ocupam nesta instância do Weaveling.
instance-storage-accounts = Contas
instance-storage-find = Buscar uma conta
instance-storage-find-hint = Nome ou e-mail
instance-storage-none = Nenhuma conta ocupa espaço ainda.
instance-storage-no-match = Nenhuma conta corresponde.
instance-storage-own-limit = Limite próprio
instance-storage-change-limit = Alterar o limite
instance-storage-limit-heading = Limite de armazenamento de { $name }
instance-storage-limit-hint = Sem um limite próprio, a conta tem o limite padrão para contas.
instance-storage-limit-amount = Limite
instance-storage-limit-unit = Unidade
instance-storage-limit-invalid = Digite um número maior que 0.
instance-storage-limit-cancel = Cancelar
instance-storage-limit-default = Usar o limite padrão
instance-storage-limit-save = Salvar

instance-storage-projects = Projetos
instance-storage-find-project = Buscar um projeto
instance-storage-find-project-hint = Nome do projeto
instance-storage-no-projects = Nenhum projeto ocupa espaço ainda.
instance-storage-no-project-match = Nenhum projeto corresponde.
instance-storage-owners = Proprietários: { $names }
refused-picture-id-invalid = Esse não é um identificador de imagem válido.
refused-language-unknown = O Weaveling não fala esse idioma.
refused-asset-in-use = Este arquivo ainda está em uso, por isso não pode ser excluído.
your-account-picture-hint = Aparece no cabeçalho e onde quer que os membros sejam listados.
your-account-picture-choose = Escolher uma imagem…
your-account-picture-change = Trocar a imagem…
your-account-picture-remove = Remover a imagem
your-account-picture-unreadable = Não foi possível ler este arquivo como imagem.
picture-replaced-heading = O que fazer com a sua imagem anterior?
picture-replaced-hint = Você pode guardá-la como arquivo no seu armazenamento ou excluí-la para sempre.
picture-keep = Guardar como arquivo
picture-delete = Excluir
picture-frame-heading = Escolha o que a sua imagem mostra
picture-frame-hint = Arraste a imagem para movê-la e aproxime com o controle deslizante. O círculo mostra o que os outros veem.
picture-frame-move = A imagem. Arraste-a ou use as setas para movê-la.
picture-frame-zoom = Zoom
picture-frame-confirm = Usar esta imagem
picture-removed-heading = Remover a sua imagem?
picture-removed-hint = Você pode guardar a imagem como arquivo no seu armazenamento ou excluí-la para sempre.
picture-remove-keep = Remover, guardar o arquivo
picture-remove-delete = Remover e excluir o arquivo
your-account-security-on = O login em duas etapas está ativado
your-account-security-off = Ainda não há uma segunda etapa configurada
your-account-codes-left = Restam { $left } de 10 códigos de recuperação
your-account-security-manage = Gerenciar a segurança
your-account-storage-link = Suas mídias
your-account-notifications-hint = Escolha como você fica sabendo de menções, do que é compartilhado com você e de mudanças de papel.
your-account-notifications-link = Escolher como você é avisado
links-open = Compartilhar…
copy-bar = Esta cópia
watching = Acompanhar
watching-told = Ser avisado de novos comentários nesta cópia
copy-watched = Você acompanha esta cópia.
links-title = Links para “{ $copy }”
links-intro = Quem segue um link lê esta cópia e comenta nela, e nada mais do projeto. Os comentários ficam quando um link é retirado.
links-new = Novo link
links-none = Ainda não há links. Crie um para compartilhar esta cópia com pessoas de fora do projeto.
links-joined = { $joined } entraram
links-joined-of = { $joined } de { $at_most } entraram
links-password = pede uma senha
links-made = criado { $day }
links-withdrawn-on = retirado { $day }
links-copy = Copiar link
links-withdraw = Retirar
links-withdraw-asked = Ninguém mais entra por ele, e quem entrou não pode voltar. Os comentários ficam.
links-withdraw-confirm = Retirar de vez
links-keep = Manter
links-show-all = { $withdrawn ->
        [0] Mostrar todos os { $count } links
       *[other] Mostrar todos os { $count } links, { $withdrawn } deles retirados
    }
links-close = Fechar
links-new-title = Um novo link
links-purpose = Para que serve
links-purpose-hint = Só você e os outros autores veem isto, para distinguir os links.
links-how-many = Quantos podem entrar
links-anyone = Qualquer um com ele
links-at-most = No máximo
links-at-most-count = No máximo esta quantidade
links-counted = Conta quem entra, não quem volta.
links-ask-password = Pedir uma senha
links-password-field = A senha
links-password-once = Passe-a adiante agora: ela não é mostrada de novo.
links-until = O link funciona até a cópia fechar, ou até você retirá-lo.
links-make = Criar o link
links-tab = Links · { $count }
joined-tab = Quem entrou · { $count }
known-tab = Convidados conhecidos · { $count }
links-tab-short = Links
joined-tab-short = Entraram
known-tab-short = Conhecidos
known-none = Ainda não é possível convidar ninguém de novo. Os convidados aparecem aqui quando permitem isso ao entrar.
known-copy = leu { $copy }
known-contacted = último contato { $day }
known-with-account = tem uma conta
known-invite = Convidar para { $copy }
known-invited = Convidado
known-in-copy = Em { $copy }
known-remove = Remover
known-remove-asked = Remover { $name }?
known-remove-only-hint = A pessoa continua lendo onde entrou, mas você não pode mais convidá-la de novo, e ela não recebe mais e-mails quando é mencionada.
known-remove-entirely-hint = Como se ela tivesse pedido para ser esquecida: o acesso termina, os rascunhos são apagados e o nome e o endereço são esquecidos. O que ela enviou fica.
known-keep = Manter
known-remove-only = Só desta lista
known-remove-entirely = Por completo
links-invite = Convidar por e-mail
invite-title = Convidar por e-mail
invite-addresses = Endereços de e-mail ou convidados conhecidos
invite-addresses-hint = Separe-os com vírgulas ou quebras de linha, ou cole uma lista. Cada um recebe um link próprio, pelo qual só essa pessoa pode entrar.
invite-remove = Remover { $address }
invite-not-an-address = “{ $address }” não é um endereço de e-mail.
invite-too-many = No máximo { $max } de uma vez.
invite-language = Idioma do convite
invite-language-hint = O e-mail é escrito nesse idioma. No início, é o idioma em que você usa o Weaveling.
invite-suggested = Convidados conhecidos
invite-known-told = Convidados conhecidos são avisados no idioma com que entraram.
invite-password-tell = Diga você mesmo a senha, por e-mail, por mensagem ou pessoalmente. O convite só diz que o link pede uma; ele nunca contém a senha.
invite-until = Os links funcionam até a cópia fechar, ou até você retirá-los.
invite-send = { $count ->
        [one] Enviar o convite
       *[other] Enviar { $count } convites
    }
links-for-one = para uma pessoa
links-known = convidado conhecido
links-told-by-notice = avisado por notificação
links-mail-again = Enviar de novo
links-mail-again-asked = Enviar o convite de novo para { $address }? Ele traz o mesmo link de antes.
links-mail-again-confirm = Enviar de novo
links-more = Mais sobre { $link }
invited = { $count ->
        [one] O convite está a caminho.
       *[other] { $count } convites estão a caminho.
    }
joined-none = Ninguém entrou ainda.
joined-through = por “{ $purpose }”
joined-on = entrou em { $day }
joined-with-account = tem uma conta
joined-by-email = contactável por e-mail
joined-no-email = sem e-mail
joined-shut-out-on = excluído em { $day }
joined-former-account = Uma conta antiga
joined-shut-out = Excluir
joined-let-back-in = Deixar entrar de novo
joined-shut-out-asked = Excluir { $name }? A pessoa não poderá mais ler esta cópia nem comentá-la. O feedback já dado fica. Rascunhos não enviados são descartados após 7 dias, a menos que você a deixe entrar de novo.
joined-keep = Manter
joined-shut-out-confirm = Excluir
joined-send-again = Enviar o link de novo
joined-send-again-asked = Enviar um link novo para { $name }? Ele vai por e-mail ao endereço deixado. O link atual deixa de funcionar, e a pessoa sai da sessão em todos os dispositivos até abrir o novo. O feedback já dado fica.
joined-send-again-confirm = Enviar de novo
joined-sent-again = link novo enviado
joined-not-sent-again = não enviado
guest-shared-by = { $by } compartilha com você
guest-shared = Compartilhado com você
guest-open-until = aberto aos seus comentários até { $day }
guest-open = aberto aos seus comentários
guest-password = Senha
guest-password-hint = O acesso exige uma senha.
guest-name = Seu nome
guest-name-hint = Os autores o veem junto aos seus comentários.
guest-email = Seu e-mail, se quiser
guest-email-hint = Enviamos seu próprio link para você voltar de qualquer dispositivo. Ele também permite que os autores mencionem você. Ninguém vê o endereço.
guest-email-invited-hint = Preenchido a partir do seu convite. Enviamos seu próprio link para voltar de qualquer aparelho. Mude-o, ou apague-o se preferir não informar.
guest-mentions-by-mail = Avise-me por e-mail quando alguém me mencionar
guest-mentions-by-mail-hint = Quem trabalha nela pode mencionar você em um comentário. Cada e-mail diz como parar de recebê-los.
guest-start = Começar a ler
guest-as-yourself = Ler como { $name }
guest-as-yourself-hint = Seus comentários levam seu nome. Você entra só nesta cópia, não no projeto.
guest-as-guest-instead = Entrar como convidado
guest-for-account = Este convite foi feito para a sua conta. Entre e você o encontrará nas suas notificações.
guest-for-account-sign-in = Entrar
guest-how-to-read = Como você quer ler?
guest-way-guest = Como convidado
guest-way-guest-hint = Só um nome. Sem conta.
guest-way-new-account = Com uma conta nova
guest-way-new-account-hint = Tudo o que é compartilhado com você fica em um só lugar.
guest-way-sign-up = Cadastrar-se…
guest-sign-up-to-read = Cadastre-se para ler “{ $subject }”. Depois você lê com o seu nome.
guest-way-account = Com a sua conta
guest-way-account-hint = Entre aqui. Depois você lê com o seu nome.
guest-way-sign-in = Entrar…
guest-sign-in-to-read = Entre para ler “{ $subject }”. Depois você lê com o seu nome.
guest-another-way = Ler de outro jeito
guest-own-link-title = Seu próprio link
guest-own-link = Ele traz você de volta como você mesmo, em qualquer dispositivo. Guarde-o para você: quem o tiver lê e escreve como você.
guest-own-link-label = Seu próprio link
guest-copy-own-link = Copiar
guest-own-link-mailed = Também o enviamos para o seu e-mail.
shared-with-you = Compartilhado com você
shared-listings = Suas listas
shared-with-you-tagline = Obras que outras pessoas pediram para você ler. Você dá sua opinião; elas continuam sendo delas.
shared-with-you-empty = Nada foi compartilhado com você ainda.
shared-reading-copy = Cópia de leitura
shared-reading-copy-by = Cópia de leitura · compartilhada por { $by }
shared-closed-on = fechada para opiniões em { $day }
shared-drafts-waiting = { $drafts ->
        [one] { $drafts } rascunho não enviado
       *[other] { $drafts } rascunhos não enviados
    }
shared-joined = você entrou em { $day }
guest-nowhere-title = Este link não leva a lugar nenhum
guest-nowhere = Talvez tenha sido retirado ou excluído. Pergunte a quem o enviou para você.
guest-sign-in-nowhere = Um link recebido por e-mail dá acesso uma vez, dentro de sete dias. Seu próprio link continua trazendo você de volta.
guest-full-title = Este link não deixa mais ninguém entrar
guest-full = Todos para quem ele foi feito já entraram. Peça um só seu a quem o enviou para você.
guest-closed-title = Isto está fechado
guest-closed = Não pode mais ser lido nem comentado.
guest-welcome-back = Olá de novo, { $name }
guest-reading-now = Você está lendo
guest-drafts-waiting = { $drafts ->
        [one] Seu rascunho espera por você.
       *[other] Seus { $drafts } rascunhos esperam por você.
    }
guest-go-on-reading = Continuar lendo
guest-open-comment = Abrir o comentário
guest-no-session-title = Você não está lendo aqui como convidado
guest-no-session = Abra seu próprio link para continuar lendo.
guest-menu = Menu de { $name }
guest-rename = Mudar seu nome
guest-rename-save = Salvar
guest-send-link = Enviar meu link de novo
guest-link-sent = Um novo link está a caminho do seu e-mail. O anterior não funciona mais, e seus outros dispositivos foram desconectados.
guest-link-not-sent = Não foi possível enviar seu link. Tente de novo em um instante.
guest-mentions-mail = E-mail quando me mencionarem
guest-mentions-on = Vamos avisar você por e-mail quando alguém mencionar você.
guest-mentions-off = Não vamos mais avisar você por e-mail quando alguém mencionar você.
guest-invite-again = Os autores podem me convidar de novo
guest-invite-again-hint = Eles poderão convidar você mais tarde para ler mais desta obra. Você pode desfazer isso quando quiser.
guest-invite-again-item = Autores podem me convidar
guest-invite-again-on = Os autores podem convidar você de novo.
guest-invite-again-off = Os autores não vão mais convidar você.
guest-forget = Esquecer-me
guest-forget-title = Sair e ser esquecido?
guest-forget-hint = Você deixa esta obra como convidado. Suas sessões terminam em todos os dispositivos e seus rascunhos são apagados. Seu nome e seu endereço são esquecidos. Seus comentários ficam com os autores, sem o seu nome, a não ser que você os apague abaixo. Isso não pode ser desfeito.
guest-forget-confirm = Esquecer-me
guest-forget-block = Não me convidar mais para esta obra
guest-forget-block-hint = Para isso, só uma impressão digital do seu endereço é guardada, nunca o próprio endereço.
guest-forget-comments = Apagar meus comentários
guest-forget-comments-hint = Eles aparecerão como “Comentário apagado”. As respostas dos outros ficam.
guest-forgotten-title = Você foi esquecido
guest-forgotten = Seu nome, seu endereço e seus rascunhos não existem mais.
guest-forget-nowhere = O link para esquecer você não está completo. Copie-o de novo, inteiro, do e-mail.
guest-consent-not-saved = Não foi possível salvar. Tente de novo em um momento.
guest-leave = Sair neste dispositivo
guest-not-left = Não foi possível sair agora. Tente de novo em um instante.
guest-not-you = Não é você?
guest-shut-out-title = Você não pode mais ler isto
guest-shut-out = Os autores fecharam isto para você. O que você lhes enviou fica com eles.
guest-own-link-again = Entrou em outro dispositivo? Receba seu próprio link de novo
guest-own-link-again-email = O e-mail com que você entrou
guest-own-link-again-hint = Um link novo vai para ele. O antigo deixa de funcionar, e onde ainda estiver aberto, você é desconectado.
guest-own-link-send = Enviar
guest-own-link-on-its-way = Se você entrou com esse endereço, um link novo está a caminho.
unsubscribed-title = Você não recebe mais e-mails de { $instance }
unsubscribed-hint = Ninguém mais pode fazer esta instância do Weaveling enviar e-mails a você: nem convites, nem menções, nem avisos. Os e-mails que você mesmo pede, como um código para entrar, continuam chegando.
unsubscribed-undo = Voltar a receber e-mails
unsubscribed-again-title = Você volta a receber e-mails de { $instance }
unsubscribed-again-hint = Convites, menções e avisos chegam a você como antes.
unsubscribed-redo = Parar os e-mails mesmo assim
unsubscribed-nowhere-title = Este link não leva a lugar nenhum
unsubscribed-nowhere = O link no fim de um e-mail interrompe os e-mails. Copie-o de novo, inteiro, do e-mail.
