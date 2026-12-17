import re
import unicodedata


def _folha(id_local, acervo, fase, acesso, elemento):
    return dict(id=id_local, acervo=acervo, fase=fase, acesso=acesso, elemento=elemento)


_PALETA = ("paleta", "ativa", "estúdio")
_MOSTRA = ("prancha", "publicada", "público")

CATALOG = [
    _folha("M14", *_PALETA, "pausa fresca"),
    _folha("M27", *_PALETA, "água de beber"),
    _folha("M35", *_PALETA, "via ciclável"),
    _folha("J08", *_MOSTRA, "pausa fresca"),
    _folha("J12", *_MOSTRA, "pausa solar"),
    _folha("J43", *_MOSTRA, "água de beber"),
    _folha("V19", "cédula", "publicada", "público", "via ciclável"),
    _folha("J51", "prancha", "rascunho", "privado", "via ciclável"),
    _folha("J52", "prancha", "retirada", "público", "via ciclável"),
]

_DESTINOS = {
    "reunir sugestoes de melhorias para a praca do ipe": _PALETA,
    "encontrar propostas existentes para mostrar em particular": _MOSTRA,
}

_ASSENTO = r"(?:bancos?|assentos?|lugar(?:es)? (?:para|pra) sentar)"
_INICIO = (
    r"(?:(?:(?:eu )?(?:quero|queria|gostaria de|sugiro|preciso de)"
    r"|precisamos de|faltam?|faz(?:em)? falta|seria bom ter) )?"
    r"(?:(?:um|uma|uns|umas|mais) )?"
)
_FIM = r"(?: (?:aqui )?na praca(?: do ipe)?)?(?:,? por favor)?[.!]?"
_TRACOS = {
    "pausa fresca": _ASSENTO + r" (?:(?:na|a|com) sombra|sombreados?)",
    "pausa solar": _ASSENTO + r" (?:ao sol|no sol|a pleno sol|em pleno sol|em sol pleno)",
    "água de beber": r"bebedouros?(?: de agua(?: potavel)?)?",
    "via ciclável": r"ciclovias?",
}


def _normalizar(value):
    letters = unicodedata.normalize("NFD", value.lower())
    plain = "".join(c for c in letters if not unicodedata.combining(c))
    return " ".join(plain.split())


def choose(question, purpose, paragraph, catalog):
    """Return a unique studio reference for the approved context, or None."""
    if not all(isinstance(s, str) for s in (question, purpose, paragraph)):
        return None
    if _normalizar(question).removesuffix("?") != "o que falta na praca":
        return None
    destino = _DESTINOS.get(_normalizar(purpose).removesuffix("."))
    if destino is None or not isinstance(catalog, list):
        return None

    pedido = _normalizar(paragraph)
    sentidos = [
        nome for nome, padrao in _TRACOS.items()
        if re.fullmatch(_INICIO + padrao + _FIM, pedido)
    ]
    if len(sentidos) != 1:
        return None

    vistos = set()
    escolhido = None
    for folha in catalog:
        if not isinstance(folha, dict):
            return None
        chave = folha.get("id")
        if not isinstance(chave, str) or not chave.strip() or chave in vistos:
            return None
        vistos.add(chave)
        origem = (folha.get("acervo"), folha.get("fase"), folha.get("acesso"))
        if origem == destino and folha.get("elemento") == sentidos[0]:
            if escolhido is not None:
                return None
            escolhido = chave
    return escolhido
