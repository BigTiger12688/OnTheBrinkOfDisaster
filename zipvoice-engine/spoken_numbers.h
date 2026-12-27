#pragma once
#include <algorithm>
#include <cctype>
#include <string>

namespace spoken {
using std::string;
inline bool digit(char c) { return c >= '0' && c <= '9'; }
inline const char *const zh_digit[] = {"零","一","二","三","四","五","六","七","八","九"};
inline const char *const en_digit[] = {"zero","one","two","three","four","five","six","seven","eight","nine","ten",
    "eleven","twelve","thirteen","fourteen","fifteen","sixteen","seventeen","eighteen","nineteen"};

inline string chinese(int value) {
    if(value<10) return zh_digit[value];
    if(value>=10000) {
        int rest=value%10000;
        return chinese(value/10000)+"万"+(rest && rest<1000?"零":"")+
               (rest>=10&&rest<20?"一":"")+(rest?chinese(rest):"");
    }
    string out;
    int place=1000;
    bool zero=false;
    for(auto unit:{"千","百","十",""}) {
        int d=(value/place)%10;
        if(!d) zero=!out.empty();
        else {
            if(zero) out+="零";
            if(!(place==10&&d==1&&out.empty())) out+=zh_digit[d];
            out+=unit;
            zero=false;
        }
        place/=10;
    }
    return out;
}

inline string english(int value) {
    if(value<20) return en_digit[value];
    if(value<100) {
        static const char *const tens[]={"","","twenty","thirty","forty","fifty","sixty","seventy","eighty","ninety"};
        return string(tens[value/10])+(value%10?" "+english(value%10):"");
    }
    int factor=value>=1000000?1000000:(value>=1000?1000:100);
    return english(value/factor)+(factor==100?" hundred":factor==1000?" thousand":" million")+
        (value%factor?" "+english(value%factor):"");
}

inline string spell(const string &digits,bool en) {
    string out;
    for(char c:digits) {
        if(en&&!out.empty())out+=" ";
        out+=en?en_digit[c-'0']:zh_digit[c-'0'];
    }
    return out;
}

inline string normalize(string text,bool en) {
    // The sherpa ZipVoice phoneme lexicons omit digits. Convert raw numbers
    // in custom templates, leaving the application's spoken time fields intact.
    for(int d=0;d<10;++d) {
        string fullwidth="\xef\xbc";
        fullwidth+=char(0x90+d);
        size_t pos=0;
        while((pos=text.find(fullwidth,pos))!=string::npos) text.replace(pos,3,1,char('0'+d));
    }
    string out;
    auto following=[&](size_t i,const char *p) {return text.compare(i,std::char_traits<char>::length(p),p)==0;};
    for(size_t i=0;i<text.size();) {
        if(!digit(text[i])) { out+=text[i++]; continue; }
        size_t begin=i, output_start=out.size();
        while(i<text.size()&&digit(text[i])) ++i;
        string digits=text.substr(begin,i-begin);
        if(en&&!out.empty()&&std::isalpha((unsigned char)out.back()))out+=' ';
        int n=digits.size()<=6?std::stoi(digits):-1;
        if(digits.size()<=2&&n<24&&i+2<text.size()&&text[i]==':'&&digit(text[i+1])&&digit(text[i+2])&&
           text[i+1]<'6'&&(i+3==text.size()||!digit(text[i+3]))) {
            const int minute=std::stoi(text.substr(i+1,2));
            i+=3;
            if(en)out+=english(n)+(minute?(minute<10?" oh ":" ")+english(minute):" o'clock");
            else out+=chinese(n)+"点"+(minute?(minute<10?"零":"")+chinese(minute)+"分":"整");
            if(i+2<text.size()&&text[i]==':'&&digit(text[i+1])&&digit(text[i+2])&&text[i+1]<'6') {
                const int sec=std::stoi(text.substr(i+1,2));
                i+=3;
                if(sec)out+=en?" and "+english(sec)+(sec==1?" second":" seconds"):chinese(sec)+"秒";
            }
            continue;
        }
        if(n<0||(digits.size()>1&&digits[0]=='0')||(!en&&following(i,"年")&&digits.size()==4)) out+=spell(digits,en);
        else if(en) out+=english(n);
        else if(n==2&&(following(i,"天")||following(i,"小时")||following(i,"分钟")||following(i,"秒"))) out+="两";
        else out+=chinese(n);
        if(i+1<text.size()&&text[i]=='.'&&digit(text[i+1])) {
            begin=++i;
            while(i<text.size()&&digit(text[i]))++i;
            out+=en?" point ":"点";
            out+=spell(text.substr(begin,i-begin),en);
        }
        if(i<text.size()&&text[i]=='%') {
            ++i;
            if(en)out+=" percent";
            else out.insert(output_start,"百分之");
        }
        if(en&&i<text.size()&&std::isalpha((unsigned char)text[i])) out+=' ';
    }
    return out;
}
}
