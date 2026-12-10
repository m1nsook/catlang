"""CatLang public compiler API."""
from .compiler import CatSyntaxError, compile_source, transpile, execute

__version__ = "0.1.2"
__all__ = ["CatSyntaxError", "compile_source", "transpile", "execute"]
