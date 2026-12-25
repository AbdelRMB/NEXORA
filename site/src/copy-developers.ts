import type { Lang } from './copy'

const fr = {
  title: 'Écrire une extension',
  body: "Une extension est un fichier .dwx : un manifest, du code WebAssembly et votre signature. Elle tourne isolée, sans accès au système, et ne reçoit que ce que l'utilisateur a accepté.",
  manifest: {
    title: 'Le manifest',
    body: "Il dit qui est l'extension, ce qu'elle ajoute et ce qu'elle demande. L'identifiant est un nom de domaine inversé, à vous pour toujours une fois accepté. Chaque page et chaque commande a un nom en anglais, et en français si vous le voulez.",
  },
  code: {
    title: 'Le code',
    body: "Tout langage qui se compile en WebAssembly convient. Voici un exemple complet en Rust, sans dépendance. Dans Cargo.toml, déclarez crate-type = [\"cdylib\"].",
    build: 'Compiler',
    events: "À chaque événement, NEXORA appelle nexora_run avec la longueur d'un message JSON à lire. Rien ne reste en mémoire entre deux événements : ce qui doit durer va dans storage.",
  },
  tables: {
    events: ['Événement', 'Quand'],
    eventRows: [
      ['{"type":"view","id":…}', 'Une page est ouverte'],
      ['{"type":"command","id":…}', 'Une commande est lancée'],
      ['{"type":"action","view":…,"id":…,"values":{…}}', 'Un bouton est utilisé ; values contient les champs'],
    ],
    calls: ['Demande', 'Permission', 'Réponse'],
    callRows: [
      ['projects.list', 'projects:read', 'Identifiant et nom de chaque projet'],
      ['git.status · project', 'git:read', 'Branche, fichiers indexés, modifiés, non suivis, avance et retard'],
      ['files.list · project', 'files:read:project', 'Fichiers que Git n\'ignore pas, sans les secrets'],
      ['files.read · project, path', 'files:read:project', 'Texte du fichier'],
      ['notifications.send · text', 'notifications:send', 'Rien. 3 par événement au plus'],
      ['storage.keys, storage.get · key', 'storage:own', 'Ce que vous avez gardé'],
      ['storage.set · key, value', 'storage:own', 'Rien. 5 Mio et 1 000 clés au plus'],
      ['http.send · method, url, headers, body', 'network:<domaine>', 'Statut, en-têtes et corps. HTTPS et ce domaine seulement'],
    ],
    blocks: ['Bloc', 'Champs'],
  },
  events: 'Les événements',
  calls: 'Ce que vous pouvez demander',
  callsBody: 'Une demande est un objet JSON avec le champ call. La réponse contient ok ou error. Un refus ne casse pas votre extension : dites-le à l\'utilisateur.',
  blocks: 'Ce que vous pouvez afficher',
  blocksBody: "Vous répondez { \"message\": …, \"screen\": { \"blocks\": […] } }, les deux facultatifs. NEXORA dessine la page avec ses propres composants.",
  limits: 'Limites : 64 Mio de mémoire, environ une seconde de calcul et 200 demandes par événement, 300 blocs par page. Une extension qui les dépasse est désactivée.',
  sign: {
    title: 'Signer le fichier',
    body: "Tout se passe dans cette page : ni votre code ni votre clé ne sont envoyés. Gardez la clé en lieu sûr et ne la donnez à personne. Sans elle, vous ne pourrez plus publier de mise à jour.",
    manifest: 'Manifest (.json)',
    code: 'Code (.wasm)',
    key: 'Clé (.key)',
    choose: 'Choisir',
    newKey: 'Créer une clé',
    make: 'Créer le fichier .dwx',
    done: (name: string) => `${name} est prêt. Essayez-le dans NEXORA : Extensions, puis Installer depuis un fichier.`,
    unsupported: 'Votre navigateur ne sait pas signer avec Ed25519. Utilisez une version récente de Chrome, Edge, Firefox ou Safari.',
  },
  submit: {
    title: 'Le proposer au catalogue',
    body: "Connectez-vous, envoyez le fichier et, si possible, le lien vers le code source. Vous voyez la réponse dans votre compte. Pour une mise à jour, augmentez la version et signez avec la même clé.",
    button: 'Proposer une extension',
  },
}
type DevCopy = typeof fr

const en: DevCopy = {
  title: 'Write an extension',
  body: 'An extension is a .dwx file: a manifest, WebAssembly code and your signature. It runs isolated, without access to the system, and only gets what the user accepted.',
  manifest: {
    title: 'The manifest',
    body: 'It says who the extension is, what it adds and what it asks for. The identifier is a reversed domain name, yours for good once accepted. Each page and command has a name in English, and in French if you like.',
  },
  code: {
    title: 'The code',
    body: 'Any language that compiles to WebAssembly will do. Here is a complete example in Rust, without dependencies. In Cargo.toml, declare crate-type = ["cdylib"].',
    build: 'Build',
    events: 'For each event, NEXORA calls nexora_run with the length of a JSON message to read. Nothing stays in memory between two events: what has to last goes in storage.',
  },
  tables: {
    events: ['Event', 'When'],
    eventRows: [
      ['{"type":"view","id":…}', 'A page is opened'],
      ['{"type":"command","id":…}', 'A command is run'],
      ['{"type":"action","view":…,"id":…,"values":{…}}', 'A button is pressed; values holds the fields'],
    ],
    calls: ['Request', 'Permission', 'Answer'],
    callRows: [
      ['projects.list', 'projects:read', 'Identifier and name of each project'],
      ['git.status · project', 'git:read', 'Branch, staged, modified and untracked files, ahead and behind'],
      ['files.list · project', 'files:read:project', 'Files that Git does not ignore, without the secrets'],
      ['files.read · project, path', 'files:read:project', 'Text of the file'],
      ['notifications.send · text', 'notifications:send', 'Nothing. 3 per event at most'],
      ['storage.keys, storage.get · key', 'storage:own', 'What you kept'],
      ['storage.set · key, value', 'storage:own', 'Nothing. 5 MiB and 1,000 keys at most'],
      ['http.send · method, url, headers, body', 'network:<domain>', 'Status, headers and body. HTTPS and this domain only'],
    ],
    blocks: ['Block', 'Fields'],
  },
  events: 'The events',
  calls: 'What you can ask for',
  callsBody: 'A request is a JSON object with a call field. The answer holds ok or error. A refusal does not break your extension: tell the user.',
  blocks: 'What you can show',
  blocksBody: 'You answer { "message": …, "screen": { "blocks": […] } }, both optional. NEXORA draws the page with its own components.',
  limits: 'Limits: 64 MiB of memory, about one second of work and 200 requests per event, 300 blocks per page. An extension that goes past them is turned off.',
  sign: {
    title: 'Sign the file',
    body: 'Everything happens in this page: neither your code nor your key is sent. Keep the key in a safe place and give it to no one. Without it, you can no longer publish an update.',
    manifest: 'Manifest (.json)',
    code: 'Code (.wasm)',
    key: 'Key (.key)',
    choose: 'Choose',
    newKey: 'Make a key',
    make: 'Make the .dwx file',
    done: (name) => `${name} is ready. Try it in NEXORA: Extensions, then Install from a file.`,
    unsupported: 'Your browser cannot sign with Ed25519. Use a recent version of Chrome, Edge, Firefox or Safari.',
  },
  submit: {
    title: 'Submit it to the catalogue',
    body: 'Sign in, send the file and, if you can, the link to the source code. You see the answer in your account. For an update, raise the version and sign with the same key.',
    button: 'Submit an extension',
  },
}
export const developerCopies: Record<Lang, DevCopy> = { fr, en }
